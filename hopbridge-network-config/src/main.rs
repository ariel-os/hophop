// SPDX-FileCopyrightText: Copyright Christian Amsüss <chrysn@fsfe.org>, Silano Systems
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Helper program to configure IP addresses and other network interface details on a PC that has
//! bridged access to a hophop network.
//!
//! Security promises
//! =================
//!
//! This program promises to uphold two properties:
//!
//! * The only modifications it will make on the system's state are on one network inteface (the
//!   one named in its only argument), and there it will only set some sysctl values, add or
//!   remove IPv6 addresses, and take the interface up or down.
//!
//!   These are useful together with `sudo`, or when started as root, and stdin is controlled by a
//!   user.
//!
//! * If the `CAP_NET_ADMIN` capability is permitted but not effective, it verifies that the
//!   interface is a tun/tap interface owned by the user running this program.
//!
//!   These make it practical to run `setcap cap_net_admin=p` on the binary, which allows any user
//!   to run it with `CAP_NET_ADMIN`, but its internal checks limit that capability to that user's
//!   devices.
//!
//! Style and Dependencies
//! ======================
//!
//! This is written in a very minimal, nothing-fancy style of Rust, as it needs to be run with
//! elevated privileges.
//!
//! We can't do fully without dependencies, because
//!
//! - that'd mean calling out to `iproute2`, and as we can't delete all prior network addresses
//!   without knowing them, and that'd mean parsing `iproute2` output. Conveniently, the
//!   netlink-bindings family is reasonably compact and comprehensive.
//!
//! - doing capability management through raw libc calls is not better than using a library for
//!   that purpose.
//!
//! However, this crate uses no fancy error handling or command line parsing.
//
// Exit codes -- no point in publicly documenting them, but convenient to have them a bit
// consistent:
//
// - 1: Help output
// - 2: Odd or wrong arguments
// - 3: Missing permissions
// - 4: Runtime errors
#![deny(clippy::complexity)]

use ip_route::reexports::ipnet::{IpNet, Ipv6Net};
use ip_route::reexports::netlink_bindings;
use std::collections::HashSet;

const HELP: &str = "Run as `hopbridge-network-config {tun-name}`. The program disables IP address auto-configuration on that interface, and waits for a set of IP addresses (in textual form, space-separated) that will be set on the interface. Each new line updates the set of addresses that are configured.";

fn drop_unneeded_caps() {
    for cap in caps::all() {
        if cap != caps::Capability::CAP_NET_ADMIN {
            caps::drop(None, caps::CapSet::Effective, cap).unwrap();
            caps::drop(None, caps::CapSet::Permitted, cap).unwrap();
        }
    }
}

/// Parses the process's arguments into a single network interface (no other argument is taken,
/// process is terminated at any trouble).
fn interface_from_argument() -> String {
    let mut args = std::env::args();
    // argv0 is the program's name.
    args.next().unwrap();

    let (Some(interface), None) = (args.next(), args.next()) else {
        eprintln!("Arguments not recognized or not well-formed. Usage: {HELP}");
        std::process::exit(2);
    };

    if interface.starts_with('-') {
        eprintln!("How to use: {HELP}");
        std::process::exit(1);
    }

    // Somewhat arbitrary sanitization, but we will use this both as an argument to calling
    // iproute2 and for opening files, so better be careful.
    if interface.is_empty() || !interface.chars().all(|c| c.is_ascii_alphanumeric()) {
        // If you run into this, relaxing the set can well be an option -- this mostly is a
        // safeguard against an interface name ../../../passwd wreaking havoc outside of /proc/sys.
        eprintln!("Interface names usually consist of numbers and letters.");
        std::process::exit(1);
    }

    interface
}

/// Inspects the capabilities available on `CAP_NET_ADMIN`. Returns true if that capability can be
/// made available by raising.
fn should_raise_caps() -> bool {
    let caps_permitted = caps::read(None, caps::CapSet::Permitted).unwrap();
    let caps_effective = caps::read(None, caps::CapSet::Effective).unwrap();
    caps_permitted.contains(&caps::Capability::CAP_NET_ADMIN)
        && !caps_effective.contains(&caps::Capability::CAP_NET_ADMIN)
}

/// Exits the process if the netif is not a tun/tap interface, or its owner is not the current
/// user.
fn verify_ownership(sock: &mut netlink_socket2::NetlinkSocket, netif: &str) {
    let mut devices = ip_route::ip_dump!(sock, "ip link show dev {netif}").unwrap();
    let (_info, attrs) = devices.recv().unwrap().unwrap();
    let linkinfo = attrs.get_linkinfo().unwrap().get_data().unwrap();
    let owner = if let netlink_bindings::rt_link::LinkinfoDataMsg::Tun(tun) = linkinfo {
        tun.get_owner().unwrap()
    } else {
        eprintln!("Device is not a tun device, can not verify ownership.");
        std::process::exit(4);
    };
    // SAFETY: This function has no prerequisites.
    let effective_user = unsafe { libc::getuid() };
    if owner != effective_user {
        eprintln!("Device is not owned by the current user.");
        std::process::exit(3);
    }
}

/// Sets `addr_gen_mode=1` (don't set link-local) and `autoconf=0` (don't do any other
/// autoconfiguration) on the named interface through sysctl.
fn disable_autoconfiguration(netif: &str) {
    println!("Setting up interface {netif} for use with a bridged hophop network.");

    let proc_sys_v6_if = std::path::Path::new("/proc/sys/net/ipv6/conf").join(netif);

    let addr_gen_mode_file = proc_sys_v6_if.join("addr_gen_mode");
    if let Err(e) = std::fs::write(&addr_gen_mode_file, b"1") {
        eprintln!(
            "Failed to write to {}, aborting (error: {e})",
            addr_gen_mode_file.display()
        );
        std::process::exit(3);
    }
    std::fs::write(proc_sys_v6_if.join("autoconf"), b"0").expect("just worked for a similar file");

    println!(
        "Configured addr_gen_mode=1 and autoconf=0: \
        The kernel will no longer attempt auto-configuration, \
        and will not set up own link-local addresses."
    );
}

/// Returns the set of all IPv6 addresses configured on the named interface.
fn list_existing_addresses(
    sock: &mut netlink_socket2::NetlinkSocket,
    ifindex: std::ffi::c_uint,
) -> HashSet<Ipv6Net> {
    let mut addresses = HashSet::new();

    let mut listed = ip_route::ip_dump!(sock, "ip -6 addr show").unwrap();
    while let Some(response) = listed.recv() {
        let (msg, attrs) = response.unwrap();
        if msg.ifa_index != ifindex {
            // Workaround-for: https://github.com/one-d-wide/netlink-bindings/issues/23
            continue;
        }

        let prefix = msg.ifa_prefixlen;

        let address = attrs
            .get_address()
            .expect("address was reported so should be present");

        let address = match address {
            std::net::IpAddr::V4(_) => panic!("IPv6 addresses were requested"),
            std::net::IpAddr::V6(address) => address,
        };

        addresses.insert(Ipv6Net::new(address, prefix).unwrap());
    }

    addresses
}

/// Splits a line by space, and parses any non-empty component as an IPv6 address with subnet mask.
fn parse_address_line(line: &str) -> HashSet<Ipv6Net> {
    line.split(' ')
        .filter_map(|a| {
            if a.is_empty() {
                None
            } else {
                Some(a.parse().expect("Addresses must be addresses with prefix"))
            }
        })
        .collect()
}

/// Reads addresses (as per [`parse_address_line()`] from stdin, takes the interface down for an
/// empty set, up for a non-empty set, and (unless the set is empty), adds or removes addresses to
/// the interface to match the set.
fn update_addresses_from_stdin(
    sock: &mut netlink_socket2::NetlinkSocket,
    ifname: &str,
    ifindex: std::ffi::c_uint,
) {
    let mut old_addresses = list_existing_addresses(sock, ifindex);

    println!(
        "Listening for addresses; old addresses ({old_addresses:?}) will be removed once the first set of addresses arrives."
    );

    for line in std::io::stdin().lines() {
        let addresses = parse_address_line(&line.expect("Failed to decode line from stdin"));

        // Let's not remove addresses when the link goes down, but keep them around, in case that
        // helps with any resumption.
        if addresses.is_empty() {
            ip_route::ip!(sock, "ip link set dev {&ifname} down")
                .expect("Failed to set link to down");
            continue;
        }

        for remove_me in old_addresses.difference(&addresses) {
            // In a longer-than-I'm-happy-to-admit debugging session where I missed that `sudo
            // target/debug/hopbridge-network-config` will not rebuild, I expanded the macro down
            // to what is about the same as in netlink-bindings' docs -- but the two lines are well
            // readable, and not doing anything the compiler can't turn into the very same code as
            // the manual version, which is kept for reference.
            /*
            use netlink_bindings::rt_addr;

            let header = rt_addr::Ifaddrmsg {
                ifa_family: ip_route::reexports::libc::AF_INET6 as u8,
                ifa_prefixlen: remove_me.prefix_len(),
                ifa_index: ifindex,
                ..Default::default()
            };

            let mut req = rt_addr::Request::new().op_deladdr_do(&header);
            req.encode()
                .push_local(remove_me.addr().into())
                .push_address(remove_me.addr().into());

            sock.request(&req).unwrap().recv_ack().unwrap()
            */
            let remove_me_any: IpNet = (*remove_me).into();
            ip_route::ip!(sock, "ip addr -6 del {remove_me_any} dev {&ifname}")
                .expect("Failed to remove IP address");
        }

        for add_me in addresses.difference(&old_addresses) {
            let add_me_any: IpNet = (*add_me).into();
            ip_route::ip!(sock, "ip addr -6 add {add_me_any} dev {&ifname}")
                .expect("Failed to add IP address");
        }

        ip_route::ip!(sock, "ip link set dev {&ifname} up").expect("Failed to set link to up");

        old_addresses = addresses;
    }
}

fn main() {
    drop_unneeded_caps();

    let ifname = interface_from_argument();

    let ifindex = ip_route::utils::get_ifindex_str(&ifname);

    if ifindex == 0 {
        eprintln!("Name {ifname:?} is not recognized as a network interface");
        std::process::exit(2);
    }

    let mut sock = netlink_socket2::NetlinkSocket::new();

    if should_raise_caps() {
        // We elevate our capabilities -- but that means we need to take even more care about our
        // contracts.
        verify_ownership(&mut sock, &ifname);
        println!("Verified that the interface is under the user's controll.");
        caps::raise(
            None,
            caps::CapSet::Effective,
            caps::Capability::CAP_NET_ADMIN,
        )
        .unwrap();
        println!("Elevated effective capabilities to include CAP_NET_ADMIN.");

        sock = netlink_socket2::NetlinkSocket::new();
    }

    disable_autoconfiguration(&ifname);

    update_addresses_from_stdin(&mut sock, &ifname, ifindex);
}

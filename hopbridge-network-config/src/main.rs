//! Helper program to configure IP addresses and other network interface details on a PC that has
//! bridged access to a hophop network.
//!
//! This is written in a very minimal, nothing-fancy style of Rust, as it needs to be run with
//! elevated privileges.
//!
//! We can't do fully without dependencies, for that'd mean calling out to `iproute2`, and as we
//! can't delete all prior network addresses without knowing them, and that'd mean parsing
//! `iproute2` output. Conveniently, the netlink-bindings family is reasonably compact and
//! comprehensive.

use ip_route::reexports::ipnet::{IpNet, Ipv6Net};
use std::collections::HashSet;

const HELP: &str = "Run as `hopbridge-network-config {tun-name}`. The program disables IP address auto-configuration on that interface, and waits for a set of IP addresses (in textual form, space-separated) that will be set on the interface. Each new line updates the set of addresses that are configured.";

#[derive(Debug)]
struct UsageError;

fn get_argument() -> Result<(std::ffi::c_uint, String), UsageError> {
    let mut args = std::env::args();
    // argv0 is the program's name.
    args.next().unwrap();
    let interface = args.next().ok_or(UsageError)?;
    if args.next().is_some() {
        return Err(UsageError);
    }

    if interface.starts_with("-") {
        eprintln!("How to use: {}", HELP);
        std::process::exit(1);
    }

    // Somewhat arbitrary sanitization, but we will use this both as an argument to calling
    // iproute2 and for opening files, so better be careful.
    if interface.is_empty() || !interface.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(UsageError);
    }

    let ifindex = ip_route::utils::get_ifindex_str(&interface);

    if ifindex == 0 {
        eprintln!("Name {interface:?} is not recognized as a network interface");
        std::process::exit(2);
    }

    Ok((ifindex, interface))
}

fn disable_autoconfiguration(netif: &str) {
    println!(
        "Setting up interface {} for use with a bridged hophop network.",
        netif
    );

    let proc_sys_v6_if = std::path::Path::new("/proc/sys/net/ipv6/conf").join(netif);

    std::fs::write(proc_sys_v6_if.join("addr_gen_mode"), b"1").unwrap();
    std::fs::write(proc_sys_v6_if.join("autoconf"), b"0").unwrap();
    println!(
        "Configured addr_gen_mode=1 and autoconf=0: \
        The kernel will no longer attempt auto-configuration, \
        and will not set up own link-local addresses."
    );
}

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

fn main() {
    let Ok((ifindex, ifname)) = get_argument() else {
        eprintln!(
            "Arguments not recognized or not well-formed. Usage: {}",
            HELP
        );
        std::process::exit(2);
    };

    let mut sock = netlink_socket2::NetlinkSocket::new();

    disable_autoconfiguration(&ifname);

    let mut old_addresses = list_existing_addresses(&mut sock, ifindex);

    println!(
        "Listening for addresses; old addresses ({old_addresses:?}) will be removed once the first set of addresses arrives."
    );

    for line in std::io::stdin().lines() {
        let line = line.unwrap();
        let addresses: HashSet<Ipv6Net> = line
            .split(" ")
            .filter_map(|a| {
                if !a.is_empty() {
                    Some(a.parse().expect("Addresses must be addresses with prefix"))
                } else {
                    None
                }
            })
            .collect();

        // Let's not remove addresses when the link goes down, but keep them around, in case that
        // helps with any resumption.
        if addresses.is_empty() {
            ip_route::ip!(sock, "ip link set dev {&ifname} down").unwrap();
            continue;
        }

        for remove_me in old_addresses.difference(&addresses) {
            // In a longer-than-I'm-happy-to-admit debugging session where I missed that `sudo
            // target/debug/hopbridge-network-config` will not rebuild, I expanded the macro down
            // to what is about the same as in netlink-bindings' docs -- but the two lines are well
            // readable, and not doing anything the compiler can't turn into the very same code as
            // the manual version, which is kept for reference.
            /*
            use ip_route::reexports::netlink_bindings::rt_addr;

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
            ip_route::ip!(sock, "ip addr -6 del {remove_me_any} dev {&ifname}").unwrap();
        }

        for add_me in addresses.difference(&old_addresses) {
            let add_me_any: IpNet = (*add_me).into();
            ip_route::ip!(sock, "ip addr -6 add {add_me_any} dev {&ifname}").unwrap();
        }

        ip_route::ip!(sock, "ip link set dev {&ifname} up").unwrap();

        old_addresses = addresses;
    }
}

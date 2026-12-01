<!--
SPDX-FileCopyrightText: Copyright Christian Amsüss <chrysn@fsfe.org>, Silano Systems
SPDX-License-Identifier: MIT OR Apache-2.0
-->
# Background: "bridge" mode

In its current form, when hophop provides network access to PC style (the "host") devices in "bridge" mode:
The data gets transported as IPv6 packets without being wrapped in a specific layer-2 wrap.
This is consistent both with how [SLIP][] (and thus [slipmux]) does it, and also with how the "tun" mode of the [tun/tap] mechanism works.

This means that the host can participate in the network directly,
without the embedded device acting as a router.

This has a few upsides:
- Other nodes in the DECT NR+ network are available with their link-local addresses.
- Address compression can be used for more efficient transport (although it is not currently used, while hophop uses NI6W mode).
- It works without routing (and in the PT role, it is a bit [unclear](https://github.com/Opener-Initiative/proposals/issues/10) how precisely that would be negotiated).
  (This means that running in FT and PT role works the same way).

Its downside is that the method the host usually has to apply network addresses do not work --
there is no DHCP or SLAAC address source, no Ethernet MAC address to set the link-local address from (and if there were, it wouldn't work: the link-local addresses are to some extent dynamic),
and there needs to be a local program or manual user interaction that sets the addresses.

[SLIP]: https://datatracker.ietf.org/doc/html/rfc1055
[slipmux]: https://datatracker.ietf.org/doc/html/draft-bormann-t2trg-slipmux-03
[tun/tap]: https://www.kernel.org/doc/html/latest/networking/tuntap.html

## Altenatives

### Routing plus Ethernet emulation

The embedded device runs a router, and presents to the PC as an Ethernet device,
e.g. by feeding into a tap interface or by implementing a USB gadget.

This not only requires routing functionality to be added to Ariel OS (which is planned),
but (for a bridge-pt) also to find out precisely how the prefix would be obtained and the route would be announced in the DECT network (the [unclear] parts of the spec).
Once those are solved, and routing is available, this can be a go-to solution for PTs.

For a bridge-ft, those are not a concern, but then again, an FT (currently: sink) will likely need the ability to interact with devices based on their link-local addresses, especially if multiple sinks are to be run as a single network.
However, it can be a good solution for more ad-ho sinks,
where a single Internet uplink is preferred over no connectivity at all.

A variant of this would be host-side routing (using SLIP-style traffic between the embedded device, but not feeding into a tun device but into a userspace process) --
this simplifies some things, but the basic challenges remain.

### Integration with the host

Adding support in Linux for DECT NR+ network interfaces would be a major undertaking;
possibly, 802.15.4 infrastructure could be reused.

A half-way step could be to make it known to network managing tools (such as NetworkManager) what a DECT NR+ interface is;
then, those tools could automate steps such as setting the `addr_gen_mode`,
setting the up/down status, and setting the addresses.
This would make the experience smoother,
but requires code that runs with elevated privileges.
When accessing a slipmux device, the tools can use CoAP directly to interact with the link state;
when managing a USB Ethernet device, some additional hacks might be needed
(and justified, because then this appears as an Ethernet interface, which it not really is).

<!--
SPDX-FileCopyrightText: Copyright Christian Amsüss <chrysn@fsfe.org>, Silano Systems
SPDX-License-Identifier: MIT OR Apache-2.0
-->
hophop star: A practical network
================================

This document describes how to run a star shaped IPv6 network:
the first practical network usable with hophop.

The network is orchestrated by a central node (the "sink" in DECT terminology)
that runs the [`bridge-ft`](../applications/bridge-ft/) application.
It interconnects different nodes that run the [`bridge-pt`](../applications/bridge-pt/) application (connecting another PC),
the [`embedded-pt`](../applications/embedded-pt/) (running a stand-alone embedded network node),
or a custom applications that follow the `embedded-pt` example.

![Illustration of the network described above in prose (two bridge-pt and an embedded-pt linked to a Nordic DECT shell, with an extra sniffer connected to one PC)](./.media/scenarios.svg#page-combination)

> *Note for those interested in the IP networking details:*
> The "bridge" mode mentioned for connection to the PC is elaborated on in [its own documentation page](bridge.md).

**Materials:** To run this, you need at a minimum two [supported embedded devices](hardware.md) (3 or more are recommended).
The examples will assume that you use an `nrf9151-dk` everywhere;
where you use different hardware, substitute the names in the command line prompts accordingly.
You also need at least one PC style system.
Running multiple bridge nodes on a single PC is possible, but requires some care to avoid inadvertently taking shortcuts.
Using link-local addresses exclusively is recommended in those situations, as it is more explicit in which interface is used where;
using network isolation is possible, but beyond the scope of this document.
All was tested on Linux,
but is likely usable in a similar way on MacOS[^1].

[^1]: If the example works for you there, especially if you need to make slight modifications, please open an [issue](https://github.com/ariel-os/hophop/issues) or [PR](https://github.com/ariel-os/hophop/pulls) describing what works or what changes were required.

Caveats
-------

* The current setup is tuned for functionality, understandability and maintainability,
  not yet for performance.
  In particular, it does not exercise any of bandwidths, latency and power budget to anywhere near its limit.
* None of the applications currently utilize persistent configuration storage,
  but start with a default configuration and take updates at runtime.
  (Worse yet, the `bridge-ft` application is configured with completely static configuration; this will be changed with the next updates).
* Setting up IP addresses involves manual steps to make actual use of the bridge mode mentioned above.
  Further automation, as well as routed modes (for cases when the bridge mode is not needed) are being worked on.

Basic setup
-----------

As with all applications, the ["Getting started" documentation](getting-started.md)
documents all required first steps.

Setting up the sink
-------------------

Your PC will participate in the network,
but the hophop devkits currently just expose network access through SLIP,
so your operating system will not pick up on the new network interface being availble.
Create one using:

```console
sink:~$ sudo ip tuntap add tun0 mode tun user $(id -u)
sink:~$ sudo ip link set up tun0
sink:~$ echo 1 | sudo tee /proc/sys/net/ipv6/conf/tun0/addr_gen_mode
```

> *Note for curious readers:* The last line is not essential, but
> setting `addr_gen_mode` to 1 ("do no generate a link-local address") keeps the kernel from adding link-local addresses at random.
> We set an explicit link-local address later, but
> not having unusable addresses that would interfere with DECT operation reduces potential causes for errors.
>
> For context, DECT NR+ uses a particular way of assigning IPv6 addresses that makes routing more stateless in some situations.
> This is efficient, but requires either of
> 1. the operating systems understanding that they participate in a DECT NR+ network,
> 2. a border router in the embedded device, or
> 3. manual IP address configuration.
> <!-- there are some wonky inbetween options similar to ND proxying, but those fall somewhere between 2 and 3 usually. -->
>
> While the hophop project is working towards providing 2. through Ariel OS, 3. is a practical solution.
> See also the docs on [bridge mode](bridge.md).

Pick one of the development kits and connect it to a PC.
To keep an overview of what does what,
take note of its programmer's serial number,
and place a post-it note on the device that says "sink" and the last few digits of the serial (in this case 23C2):

```console
sink:~$ probe-rs list
The following debug probes were found:
[0]: J-Link -- 1366:1059:001234567890 (J-Link)
```

Inside the `applications/bridge-ft` directory, now run (with example output abbreviated to some noteworty lines):

```console
sink:bridge-ft$ laze build -b nrf9151-dk -D LOG=info run -- --probe 1366:1059:001234567890
laze: project root: …
…
   Compiling hophop v0.0.1 …
…
  Programming ⠦  42% [#########-----------]
…
[INFO ] Running cluster.
[INFO ] Please set this IPv6 address on the host: fe80:0000:0000:0000:0123:abcd:0123:abcd/64
[INFO ] CoAP server identity: {8:{1:{1:2,2:'',-1:1,-2:h'a7d5c6705a6f215325384e6759ab498687e656fd29ace0be3bb57134094fd8d1'}}}
```

Following the instructions of the debug output,
set the address (note the added `/64` after the address):

```console
sink:~$ sudo ip -6 a add dev tun0 fe80:0000:0000:0000:0123:abcd:0123:abcd/64
```

> *Note for curious readers:* See the duplicate groups of `0123:abcd` in the address?
> (Your device will most certainly have other addresses, consecutive numbers are always just placeholders in this tutorial -- what matters is that those groups repeat in the address).
> That is the DECT NR+ addressing structure showing up,
> and it says that we are reaching the sink itself, as opposed to any other radio node,
> where the first group would be the address of the sink (`0123:abcd`), and the rest varies by device.

Now you can run Jelly to both locally interact with the device, and forward network traffic:

```console
sink:~$ Jelly /dev/serial/by-id/usb-SEGGER_J-Link_001234567890-if00 --network tun0

Overview (F1) Text (F2) CoAP (F3) Commands (F4) Net (F5) Help (F12) ly 🪼─
┌Text & Commands───────────────────────────────┐┌CoAP Req & Resp─────────┐
│                                              ││ ← Req(Get /.well-known/│
│                                              ││ → Res(Content/Applicati│
│                                              ││</dect-ft/assoc>;rt="tag│
│                                              ││</id>;rel="impl-info"   │
│                                              ││────────────────────────│
│                                              ││ ← Req(Get /id)         │
│                                              ││ → Res(Content/Applicati│
│                                              ││3050242967({1: "Ariel OS│
│                                              ││────────────────────────│
│                                              ││                        │
│                                              ││                        │
│                                              ││                        │
│                                              ││                        │
│                                              ││                        │
│                                              ││                        │
│                                              ││                        │
│                                              ││                        │
│                                              │└────────────────────────┘
│                                              │┌Board Info──────────────┐
└──────────────────────────────────────────────┘│OS: Ariel OS            │
┌User Input────────────────────────────────────┐│Board: nrf9151-dk       │
│Type a command, for example: help, Help, Force││0123abcdef987654        │
└──────────────────────────────────────────────┘└────────────────────────┘
✅ connected via /dev/serial/by-id/usb-SEGGER_J-Link_001234567890-if00 | N
```

This shows you that the serial port is responsive, and already exchanged some CoAP control commands,
populating the board info field and discovering all resources.

> *Note for setups beyond the tutorial:*
> When setting this up in a more permanent location (or any other non-interactive system),
> Jelly can also be run non-interactively with `--headless-network` or `--headless-configuration.
> Details of that setup are beyond the scope of this introduction.

Type `/dect-ft/assoc` and press return (and avail yourself of the tab completion provided by resource discovery);
output will be shown in the CoAP box (which can be magnified by pressing F3):

```
┌User Input────────────────────────────────────┐
│ /dect-ft/assoc                               │
└──────────────────────────────────────────────┘
 ← Req(Get /dect-ft/assoc)
 → Res(Content/ApplicationCBOR)
[_ ]
```

This indicates that the list of currently associated peers is empty.

Let's do something about that!

Setting up an embedded device
-----------------------------

Pick another device and prepare a post-it note as before;
this time, label it "embedded".

While this device will be connected to your PC for flashing, debugging and configuration,
it will run its own internal network stack (embassy-net, configured by Ariel OS),
with an own CoAP server.

Go to `applications/embedded-pt`, and run:

```console
sink:embedded-pt$ laze build -b nrf9151-dk -D LOG=info run -- --probe 1366:1059:001122334455
laze: project root: …
…
   Compiling hophop v0.0.1 …
…
  Programming ⠦  42% [#########-----------]
…
[INFO ] Scanning for network CandidateNetwork { … }
[INFO ] CoAP server identity: {8:{1:{1:2, 2:h'', -1:1, -2:h'c1e963ef8013d51d19eda8a589546b051b6dc254661c769e9719ed45e0b0d956'}}}
…
[INFO ] Got cluster beacon! Channel 1665, TX short 0x1234, TX long 0x0123abcd, network 0x87654321, 1 IEs
…
[INFO ] Learned about association: Some(Association { … })
[INFO ] Setting IPv6 address: fe80:0000:0000:0000:0123:abcd:0011:2233
```

**Check point:**
If you do not get "Got cluster beacon!" and "Learned about association" messages,
but the device keeps scanning,
something is wrong with the radio link.
Usual suspects are differing network properties (like looking for the wrong network ID, wrong credentials, or using different bands or channels),
but we did not alter those from hophop's defaults yet.
If you changed them, it might be sensible to start from a fresh checkout of hophop.
If not, check your radios:
Are antennas connected to the boards? (If not, power down the boards immediately to avoid damage the radio module).
Are the antennas free of other conductive material nearby? (A patch antenna sitting on a piece of metal may not work at all).
There should not be any need to increase transmit power beyond the default (very limiting) 10dBm,
as that is by far enough for desk-sized test setups.

> *If you already started to like Jelly:*
> You can run Jelly on this device as well.
> There is no use setting any `--network tunX` option:
> This device will not forward anything.
> However, you can explore both its application CoAP resources and its configuration through Jelly's auto-discovered commands.

From your sink device, you can now ping your new device:

```
sink:~$ ping fe80::123:abcd:11:2233%tun0 -c 4
PING fe80::123:abcd:11:2233%tun0 (fe80::123:abcd:11:2233%tun0) 56 data bytes
64 bytes from fe80::123:abcd:11:2233%tun0: icmp_seq=1 ttl=64 time=114 ms
64 bytes from fe80::123:abcd:11:2233%tun0: icmp_seq=2 ttl=64 time=116 ms
64 bytes from fe80::123:abcd:11:2233%tun0: icmp_seq=3 ttl=64 time=115 ms
64 bytes from fe80::123:abcd:11:2233%tun0: icmp_seq=4 ttl=64 time=108 ms

--- fe80::123:abcd:11:2233%tun0 ping statistics ---
4 packets transmitted, 4 received, 0% packet loss, time 3005ms
rtt min/avg/max/mdev = 107.984/113.005/115.784/2.993 ms
```

But … how would you know that address if you did *not* look at debug output?
Multicast to the rescue:

```
sink:~$ ping ff02::1%tun0 -c 2
PING ff02::1%tun0 (ff02::1%tun0) 56 data bytes
64 bytes from fe80::123:abcd:123:abcd%tun0: icmp_seq=1 ttl=64 time=0.041 ms
64 bytes from fe80::123:abcd:11:2233%tun0: icmp_seq=1 ttl=64 time=55.7 ms
```

The address `ff02::1` is the address for all IPv6 devices on the attached network segment.
The host itself answers in sub-millisecond time, but the peer ending with 11:2233 is the one we just started, and its latency is influenced by the beacon interval (default: 100ms).

> *Note on efficiency:*
> Multicast in DECT NR+ can be rather efficient in theory.
> The current implementation is hindered by not having this built into the vendor-provided MAC layer,
> so multicast is emulated rather slowly.

You can also access the new peer using CoAP:

```console
sink:~$ pipx install 'aiocoap[default]'
sink:~$ aiocoap-client 'coap://[fe80::123:abcd:11:2233%tun0]/.well-known/core'
</hello>,
</hop/assoc>; rt="tag:ariel-os.org,2026:experimental-hophop",
</hop/config>; rt="tag:ariel-os.org,2026:experimental-hophop-control",
</id>; rel=impl-info
Sink:~$ pipx run --spec 'aiocoap[prettyprint]' aiocoap-client 'coap://[fe80::123:abcd:11:2233%tun0]/hello'
Hello from hophop
sink:~$ pipx run --spec 'aiocoap[prettyprint]' aiocoap-client 'coap://[fe80::123:abcd:11:2233%tun0]/hop/assoc'
{0: 2271560481, 1: 19114957, 2: 1665, 3: [0]}
```

> *Note for cautious users:*
> `pipx` downloads software from the Python package index.
> As with the sources of the getting started guide, user discretion is advised.
> If you do not want to permanently install aiocoap in your user's environment,
> you can also replace aiocoap-client invocations with `pipx run --spec 'aiocoap[default]' aiocoap-client`;
> however, that does not alter the privileges with which it is executed.

This tells you, in the order of invocation, that
* there are several discovered resources on that server,
* that the /hello resource is represented by some text "Hello from hophop", and that
* hophop is currently associated with network 2271560481 (0x87654321), parent node 19114957 (0x123abcd), on channel 1665, with no IPv6 prefix other than the link-local one.

> *Note on security:*
> All CoAP requests above were sent unencrypted.
> That is bad<sup>[citation needed]</sup>.
> All CoAP servers in this demo are set up to support security through LAKE and OSCORE,
> hence the `CoAP server identity: {8:{1:...}}` lines.
>
> The (slightly outdated) [Ariel OS CoAP tutorial](https://christian.amsuess.com/blog/website/2025-03-27_ariel_coap/) explains how those lines can be used to authenticate your devices.

Setting up a second PC
----------------------

You can add another PC to the network with another radio device.

While this tutorial will assume two PCs, identifiers (such as the name of the tun device)
are chosen so that they work on a single PC as well.

The connectivity between the PC and the network will be established just as above with the sink, so the commands are similar;
unlike the sink, this does not open a new network, but just joins one.

Add a new network interface:

```console
pt:~$ sudo ip tuntap add tun1 mode tun user $(id -u)
pt:~$ sudo ip link set up tun1
pt:~$ echo 1 | sudo tee /proc/sys/net/ipv6/conf/tun1/addr_gen_mode
```

Connect your radio device, and find its programmer:

```console
pt:~$ probe-rs list
The following debug probes were found:
…
[3]: J-Link -- 1366:1059:002468acefff (J-Link)
```

To to `applications/bridge-pt`, and run:

```console
pt:embedded-pt$ laze build -b nrf9151-dk -D LOG=info run -- --probe 1366:1059:002468acefff
laze: project root: …
…
   Compiling hophop v0.0.1 …
…
  Programming ⠦  42% [#########-----------]
…
[INFO ] Scanning for network CandidateNetwork { … }
[INFO ] CoAP server identity: {8:{1:{1:2, 2:h'', -1:1, -2:h'2f4a490581abf81a074ffda6fa17b1b6c85535f344aebe23f2b205198d5a8219'}}}
…
[INFO ] Learned about association: Some(Association { … })
[INFO ] Please set this IPv6 address on the host: fe80:0000:0000:0000:0123:abcd:0246:8246/64
```

Following the instructions of the debug output,
set the address (note the added `/64` after the address):

```console
pt:~$ sudo ip -6 a add dev tun1 fe80:0000:0000:0000:0123:abcd:0246:8246/64
```

… and run Jelly to forward traffic:

```console
pt:~$ Jelly /dev/serial/by-id/usb-SEGGER_J-Link_002468acefff-if00 --network tun1
```

Like with the embedded-pt before, you can now ping this new device from the sink:

```console
sink:~$ ping fe80::123:abcd:246:246%tun0 -c 4
```

… and conversely, you can ping the sink from the new host:

```console
pt:~$ ping fe80::123:abcd:123:abcd%tun1 -c 4
```

Of course, you can also reach other devices on the network, such as the embedded device set up before:

```console
pt:~$ pipx run --spec 'aiocoap[prettyprint]' aiocoap-client 'coap://[fe80::123:abcd:11:2233%tun1]/hello'
Hello from hophop
```

From here, you can start exploring further:
* Use various network protocols between the PCs.
* Alter the network's parameters.
  This can be done in the PTs from Jelly by running `/hop/config` (obtaining the latest network configuration) and then running `edit`,
  which allows selecting different networks, the power save mode (default: false), or altering the own radio ID.
  The same configuration is not yet avaialble on the FT;
  there, some values are currently hard-coded and are best changed in the source code.
* Add more devices to your network, and move them away from the sink.

  Note that the sink's configuration currently limits the whole network's transmit power to 10dBm;
  this, too, can be changed in its source code.

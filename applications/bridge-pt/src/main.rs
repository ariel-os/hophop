// SPDX-FileCopyrightText: Copyright Christian Amsüss <chrysn@fsfe.org>, Silano Systems
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Runs a DECT PT and forwards IP traffic to a UART.

#![no_std]
#![no_main]

use ariel_os::log::{info, warn};

use ts_103_636_utils::identifiers::{AbsoluteChannel, LongRdId, NetworkId24};

use xarxa::Pool as _;

#[ariel_os::task(autostart)]
async fn main() {
    /* FIXME: duplicate from ../embedded-pt/ */
    info!("Initializing DECT MAC, trusting that Ariel OS did the basic setup");
    let (mut dect, dlc_tx, dlc_rx) =
        hophop::nrfxlib_mac::DectMac::create((), &hophop::peers::LogToDefmt);

    dect.systemmode_set_mac().await;

    let our_long_id = LongRdId::new(u32::from_be_bytes(
        *ariel_os::identity::device_id_bytes()
            .expect("we know this platform to have one")
            .as_ref()
            .first_chunk()
            .expect("we know this platform has sufficiently long IDs"),
    ))
    .expect("serial numbers used with examples are not so unlucky as to start with 4 byte zeros");
    info!("Our Long RD ID is {:?}", our_long_id);

    let config = hophop::association::PtConfiguration {
        power_save: false,
        networks: heapless::vec::Vec::from_slice(&[
            // The network pre-configured with Nordic DECT shell
            hophop::association::CandidateNetwork {
                beacon_interval_ms: 2_000,
                channels: heapless::vec::Vec::from_slice(&[
                    AbsoluteChannel::new(1665).expect("is a channel")
                ])
                .unwrap(),
                network_id: Some(NetworkId24::new(0x876543).expect("is not 6 digits and not 0")),
                keys: Some(hophop::association::Mode1Keys {
                    // 4A7573744164656661756C7421212121 is more readable as:
                    cipher_key: *b"JustAdefault!!!!",
                    integrity_key: *b"JustAdefault!!!!",
                }),
            },
        ])
        .unwrap(),
        rd_id: our_long_id,
    };

    /* end duplicate */

    let control_hub = DirectToSlipmuxController::new(config);

    use coap_handler_implementations::*;
    let handler = new_dispatcher()
        .at(&["hello"], SimpleRendered("Hello from hophop"))
        // FIXME generalize so it works here as well
        .below(&["hop"], control_hub.coap_server())
        // FIXME: This, as well as security, would be handled better by the Ariel OS CoAP server,
        // but right now we're sidestepping that; see laze-project.yml comment
        .with_wkc();

    embassy_futures::join::join(
        hophop::runner::Stack::new(dect, dlc_tx, dlc_rx)
            .run(ariel_os::time::Delay, &mut &control_hub),
        ariel_os::coap::coap_run(handler),
    )
    .await
    .0
}

// This has parallels with the Ni6wNetworkController, but goes into the SLIPMUX2IP/IP2SLIPMUX
// controls.
struct DirectToSlipmuxController {
    config: hophop::coap::ControllablePtConfiguration,
    association: core::cell::Cell<Option<hophop::association::Association>>,
    // FIXME: Currently, nothing sends into that
    poke: embassy_sync::channel::Channel<
        embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex,
        hophop::runner::Poke,
        // Senders can just wait, or use fallible pushing
        1,
    >,
}

impl DirectToSlipmuxController {
    fn new(initial_config: hophop::association::PtConfiguration) -> Self {
        Self {
            config: hophop::coap::ControllablePtConfiguration::new(initial_config),
            association: Default::default(),
            poke: embassy_sync::channel::Channel::new(),
        }
    }

    pub fn coap_server(&self) -> impl coap_handler::Handler + coap_handler::Reporting {
        hophop::coap::all(|| self.association.get(), &self.config)
    }
}

impl<'a> hophop::runner::MacController for &'a DirectToSlipmuxController {
    fn on_dlc_rx(&mut self, data: hophop::nrfxlib_mac::DlcDataRx) {
        if data.data().len() > ariel_os::coap::SLIPMUX_POOL.buf_capacity() {
            warn!("Packet too long");
        }

        let Some(mut buffer) = ariel_os::coap::SLIPMUX_POOL.alloc() else {
            warn!("Dropping packet -- overflow");
            return;
        };

        buffer.set_len(data.data().len());
        buffer.copy_from_slice(data.data());

        if ariel_os::coap::IP2SLIPMUX.try_send(buffer).is_err() {
            warn!("Dropping packet: Queue of IP2SLIPMUX overflew.");
        }
    }

    fn on_assoc_change(&mut self, assoc: Option<hophop::association::Association>) {
        info!("Learned about association: {:?}", assoc);

        // FIXME can we signal that over SLIP, or do we rely on the CoAP server to pick it up?
        if let Some(assoc) = assoc {
            self.association.set(Some(assoc));

            let addresses = assoc.local_ipv6_config(self.config.get().rd_id);
            info!("Please set this IPv6 addresses on the host:");
            for a in addresses {
                info!("- {}/{}", a.addr(), a.prefix_len());
            }
        } else {
            self.association.set(None);
        }
    }

    fn next_dlc_tx(
        &mut self,
    ) -> impl core::future::Future<Output = hophop::runner::DlcTxItem> + use<'a> {
        async {
            let mut received;
            loop {
                received = ariel_os::coap::SLIPMUX2IP.receive().await;
                let src_addr = received
                    .get(8..)
                    .and_then(|s| s.first_chunk())
                    .map(|s| core::net::Ipv6Addr::from_octets(*s));
                if let Some(src_addr) = src_addr
                    && let Some(assoc) = self.association.get()
                {
                    if !assoc
                        .local_ipv6_config(self.config.get().rd_id)
                        // Really only comparing the address, not the subnet -- it's about checking
                        // return "routability"
                        .any(|a| a.addr() == src_addr)
                    {
                        warn!(
                            "Packet from slipmux with source address {} might not be recognized.",
                            src_addr
                        );
                    }
                }
                let to_send = if let Some(association) = self.association.get() {
                    let copied = heapless::vec::Vec::try_from(&*received);
                    if let Ok(copied) = copied {
                        Some((1, association.parent, copied))
                    } else {
                        warn!("Dropping overly long packet");
                        None
                    }
                } else {
                    // FIXME counting
                    warn!("Dropping packet because currently not associated");
                    None
                };
                if let Some(to_send) = to_send {
                    return to_send;
                }
            }
        }
    }

    fn next_config(
        &mut self,
    ) -> impl core::future::Future<Output = hophop::association::PtConfiguration> + use<'a> {
        self.config.next()
    }

    fn next_action(
        &mut self,
    ) -> impl core::future::Future<Output = hophop::runner::Poke> + use<'a> {
        let receiver = self.poke.receiver();
        async move { receiver.receive().await }
    }
}

// SPDX-FileCopyrightText: Copyright Christian Amsüss <chrysn@fsfe.org>, Silano Systems
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Runs a DECT PT and an embedded network stack.

#![no_std]
#![no_main]

use ariel_os::log::info;

use ts_103_636_utils::identifiers::{AbsoluteChannel, LongRdId, NetworkId24};

#[ariel_os::task(autostart)]
async fn main() {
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

    let stack = ariel_os::net::network_stack().await.unwrap();

    let control_hub = hophop::embassy_net::Ni6wNetworkController::new(
        config,
        ariel_os::net::user_net_runner().await,
        stack,
    );

    embassy_futures::join::join(
        hophop::runner::Stack::new(dect, dlc_tx, dlc_rx)
            .run(ariel_os::time::Delay, &mut &control_hub),
        // FIXME: Should this get its dedicated task? That'd give it its own waker, but then we
        // can't just use the reference.
        async {
            use coap_handler_implementations::{HandlerBuilder, SimpleRendered, new_dispatcher};

            let handler = new_dispatcher()
                .at(&["hello"], SimpleRendered("Hello from hophop"))
                .below(&["hop"], control_hub.coap_server());
            ariel_os::coap::coap_run(handler).await;
        },
    )
    .await;
}

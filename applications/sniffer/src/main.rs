// SPDX-FileCopyrightText: Copyright Christian Amsüss <chrysn@fsfe.org>, Silano Systems
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Runs in RX mode and sends data out via slipmux

#![no_std]
#![no_main]

use ariel_os::log::{info, warn};

use ts_103_636_utils::identifiers::{AbsoluteChannel, NetworkId32};

use ariel_os::coap::{self, IP2SLIPMUX};

use xarxa::Pool as _;

#[derive(minicbor::Decode, minicbor::Encode, Copy, Clone, defmt::Format, Debug)]
#[cbor(map)]
struct Config {
    #[n(0)]
    channel: AbsoluteChannel,
    #[n(1)]
    network_id: Option<NetworkId32>,
}

struct ConfigStore(core::cell::Cell<Config>);

impl coap_handler_implementations::GetRenderable for &ConfigStore {
    type Get = Config;

    fn get(&mut self) -> Result<Self::Get, coap_message_utils::Error> {
        Ok(self.0.get())
    }
}

// This is just the trivial put implementation for a cell without any push notifications around
// changed state: the main loop picks it up regularly anyway.
impl coap_handler_implementations::PutRenderable for &ConfigStore {
    type Put = Config;

    fn put(&mut self, representation: &Self::Put) -> Result<(), coap_message_utils::Error> {
        self.0.set(*representation);
        Ok(())
    }
}

#[ariel_os::task(autostart)]
async fn main() {
    let dect = hophop::nrfxlib_phy::DectPhy::init_after_modem_init(())
        .await
        .unwrap();

    let config = ConfigStore(core::cell::Cell::new(Config {
        channel: const { AbsoluteChannel::new(1665).unwrap() },
        network_id: const { Some(NetworkId32::new(0x87654321).unwrap()) },
    }));

    embassy_futures::join::join(sniff(dect, &config), coap(&config)).await;
}

async fn sniff(mut dect: hophop::nrfxlib_phy::DectPhy, config: &ConfigStore) {
    // An array of 10 gives us about 100ms of continous capture; slow enough that we don't miss too
    // much at the edges, fast enough that we can switch around quickly.
    //
    // Initializing with an arbitrary value; it's overwritten at the start of every loop step
    // anyway.
    let mut channels = [const { AbsoluteChannel::new(1665).unwrap() }; 10];

    loop {
        let current_config = config.0.get();

        for c in channels.iter_mut() {
            *c = current_config.channel;
        }

        dect.rssi_bulk(
            &channels,
            current_config.network_id,
            async |event| {
                // FIXME: We'll want to have this at some point, but right now, it's using too much
                // of the 115200 default UART link.
                #[cfg(false)]
                if let Some(event) = event {
                    // we don't block for this, making RSSI reports kind of lower priority
                    if let Some(buffer) = SLIPMUX2IP.try_take() {
                        buffer.extend_from_slice(&[0x60, 0x00, 0x00]);
                        IP2SLIPMUX.send(buffer).await;
                    }
                } else {
                    warn!("RSSI pool overflow");
                }
            },
            async |receive| match receive {
                Ok(recv) => send(recv.pcc(), recv.pdc().unwrap_or(&[])).await,
                Err(pcc_error) => warn!("Can not express PCC error for Wireshark"),
            },
        )
        .await
        .unwrap();
    }
}

async fn coap(config: &ConfigStore) {
    use coap_handler_implementations::*;

    let handler = new_dispatcher().at_with_attributes(
        &["sniffconf"],
        &[coap_handler::Attribute::Interface("core.p")],
        TypeHandler::new_minicbor_2(with_get_put(config)),
    );
    coap::coap_run(handler).await;
}

async fn send(pcc: &[u8], pdc: &[u8]) {
    let Some(mut buffer) = coap::SLIPMUX_POOL.alloc() else {
        warn!("Dropping packet for lack of free buffers.");
        return;
    };

    let length_inside_udp: u16 = 10 + u16::try_from(pdc.len()).unwrap();
    let udp_length = 8 + length_inside_udp;
    let ip_length = 4 + 4 + 2 * 16 + udp_length;

    buffer.set_len(ip_length.into());

    // Building a packet out from raw here, because through Jelly it's easy to get it
    // into a Linux tun interface on which we can sniff.
    buffer[0..4].copy_from_slice(&[0x60, 0x00, 0x00, 0x00]);
    // payload length
    buffer[4..6].copy_from_slice(&udp_length.to_be_bytes());
    // next header: UDP; hop limit 1
    buffer[6..8].copy_from_slice(&[17, 1]);
    // source address
    buffer[8..24].copy_from_slice(&[0; 16]);
    // destination: link-local all nodes
    buffer[24..40].copy_from_slice(&[0xff, 0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    // UDP: source port, dest port
    buffer[40..44].copy_from_slice(&[0xb1, 0x07, 0xb1, 0x07]);
    // UDP length
    buffer[44..46].copy_from_slice(&udp_length.to_be_bytes());
    // Checksum: ignoring
    buffer[46..48].copy_from_slice(&[0, 0]);

    buffer[48..][..pcc.len()].copy_from_slice(pcc);
    buffer[48 + pcc.len()..58].copy_from_slice(&[0; 10][..10 - pcc.len()]);

    buffer[58..].copy_from_slice(pdc);

    // Waiting here ensures that we rather miss receiving than receiving when we have no chance of
    // getting a packet through anyway.
    IP2SLIPMUX.send(buffer).await;
}

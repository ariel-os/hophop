// SPDX-FileCopyrightText: Copyright Christian Amsüss <chrysn@fsfe.org>, Silano Systems
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Global queues (implemented in channels) for transporting information back from interrupts into
//! the application.

use super::error::MacError;
use super::{AssociationEndEvent, AssociationEvent, ClusterBeacon, DlcDataRx, SingletonEvent};

// This should evolve a bit
//
// So far, this is only used for the lockstepping parts, when exactly one thing is possible and
// exactly one thing happens.
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
/// Events which are only generated while the [`DectMac`] is in a `&mut self` operation that has no
/// other events. Typically, this is all kinds of global mode changes.
///
/// While we could unwrap() those already in the ISR in many cases rather than in the processing
/// task, this does carry a 1-byte return value because in *some* cases we need it (eg.
/// for [`DectMac::dlc_data_tx()`]), and then it's simpler to do it everywhere consistently.
///
/// It also carries the kindof event that triggered it: This is strictly debug information, and if
/// we ever run into performance issues before changes to the underlying MAC make this construction
/// obsolete, those can be made optional in a feature (see `SingletonEvent`).
///
/// Length is 2 to allow use for scan and scan_stop: If a scan is stopped before time, confirmation
/// of the end of scan and of the stop command will both arrive. They will be indistinguishable,
/// and that doesn't matter.
pub(crate) static SINGLETON_EVENTS: Channel<CriticalSectionRawMutex, SingletonEvent, 2> =
    Channel::new();

/// Events during a scan (maybe also during associated operation).
///
/// FIXME: How should overflow be indicated?
pub(crate) static BEACON_EVENTS: Channel<
    CriticalSectionRawMutex,
    ClusterBeacon,
    // FIXME: What's a good number?
    2,
> = Channel::new();

/// Association events in a PT
pub(crate) static ASSOCIATION_EVENTS: Channel<
    CriticalSectionRawMutex,
    Result<AssociationEvent, MacError>,
    1,
> = Channel::new();

/// Errors from associations.
///
/// This has "eventually something arrives" semantics; we don't care particularly whether it's the
/// first or the last reason.
pub(crate) static RELEASE_EVENTS: Channel<CriticalSectionRawMutex, AssociationEndEvent, 1> =
    Channel::new();

// FIXME: Ideally we'd go right into some network pool, but this is not trivial to generalize.
// FIXME: Their use is not optimized, merely functional.
// The proper way to do this is probably not to have a queue at all, but have a callback by DLC
// flow (dyn trait might really make sense here) that fills in a packet.
use embassy_sync::mutex::Mutex;
pub(crate) static PACKETS: Mutex<CriticalSectionRawMutex, heapless::Deque<DlcDataRx, 10>> =
    Mutex::new(heapless::Deque::new());
pub(crate) static PACKET_READY: Channel<CriticalSectionRawMutex, (), 1> = Channel::new();

// FIXME: Once we don't do tx() blockingly, we'll need to give this a larger size and track on the
// RX side how many are in flight.
pub(crate) static DLC_TX_DONE: Channel<CriticalSectionRawMutex, super::DlcDataTxDone, 1> =
    Channel::new();

pub(crate) static DLC_TX_OPENLOOP: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(0);

/// Association event aggregation for FTs.
pub(crate) static ASSOCIATION_STATUS: static_cell::SharedStaticCell<
    &'static dyn crate::peers::PeerStatus,
> = static_cell::SharedStaticCell::new();

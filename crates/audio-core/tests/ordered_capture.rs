use audio_core::{
    capture::{CaptureCompletion, SoloCaptureLayout},
    lifecycle::{Event, Phase},
    packing::UrbPacking,
    requests::{RequestOwner, StreamIdentity},
    spsc::FrameEnds,
};
use std::sync::atomic::{AtomicU32, AtomicU64};

fn running(identity: &mut StreamIdentity) -> RequestOwner<'_, 2> {
    let mut owner = identity.requests();
    for event in [
        Event::Probe,
        Event::ProbeReady,
        Event::Prepare,
        Event::Start,
    ] {
        assert!(owner.apply(event));
    }
    owner
}

#[test]
fn later_completion_waits_before_publishing_to_capture_fifo() {
    let mut identity = StreamIdentity::default();
    let mut owner = running(&mut identity);
    // The earlier submission uses the higher slot. Slot order is not stream order.
    let first = owner.reserve(1).unwrap();
    let second = owner.reserve(0).unwrap();
    let ready = owner.defer(second).unwrap();

    let layout = SoloCaptureLayout::prepare(UrbPacking::One, 8, 8, 8).unwrap();
    let packets = [CaptureCompletion {
        actual_length: 8,
        status: 0,
    }];
    let buffers = [[0x22; 8], [0x11; 8]];
    let (mut h, mut t) = (AtomicU32::new(0), AtomicU32::new(0));
    let mut cells = [const { AtomicU64::new(0) }; 2];
    let mut ends = FrameEnds::start(&mut h, &mut t, &mut cells, u32::MAX).unwrap();
    let mut publish = |slot: usize| {
        layout
            .publish(&packets, &buffers[slot], &mut ends.producer)
            .unwrap()
            .copied_bytes
    };

    let ready = owner
        .finish_deferred_in_order(ready, &mut publish)
        .err()
        .expect("a later completed capture must wait for the older reservation");
    let earlier = owner.defer(first).unwrap();
    let ready = owner
        .finish_deferred_in_order(ready, &mut publish)
        .err()
        .expect("the older deferred reader still owns its slot");
    assert_eq!(owner.lifecycle().inflight(), 2);
    assert!(owner.finish(second).is_none());
    assert!(owner.reserve(0).is_none());
    assert!(!ends.consumer.try_read(&mut [[0; 8]; 1]));

    assert_eq!(
        owner.finish_deferred_in_order(earlier, &mut publish).ok(),
        Some(Some(8))
    );
    let reused = owner.reserve(1).unwrap();
    assert_eq!(
        owner.finish_deferred_in_order(ready, publish).ok(),
        Some(Some(8))
    );
    let mut read = [[0; 8]; 2];
    assert!(ends.consumer.try_read(&mut read));
    assert_eq!(read, [buffers[1], buffers[0]]);
    assert_eq!(owner.finish(reused), Some(1));
    assert_eq!(owner.lifecycle().inflight(), 0);
}

#[test]
fn refusing_an_earlier_submit_unblocks_the_retained_token() {
    let mut identity = StreamIdentity::default();
    let mut owner = running(&mut identity);
    let refused = owner.reserve(0).unwrap();
    let accepted = owner.reserve(1).unwrap();
    let work = owner.defer(accepted).unwrap();
    let work = owner
        .finish_deferred_in_order(work, |_| panic!("unresolved older submit"))
        .err()
        .unwrap();
    assert_eq!(owner.finish(refused), Some(0));
    assert_eq!(
        owner.finish_deferred_in_order(work, |slot| slot).ok(),
        Some(Some(1))
    );
    assert_eq!(owner.lifecycle().inflight(), 0);
}

#[test]
fn drain_suppresses_delivery_without_waiting_for_earlier_work() {
    let (mut a, mut b) = (StreamIdentity::default(), StreamIdentity::default());
    let (mut owner, mut foreign) = (running(&mut a), running(&mut b));
    let first = owner.reserve(0).unwrap();
    let second = owner.reserve(1).unwrap();
    let work = owner.defer(second).unwrap();
    let id = foreign.reserve(1).unwrap();
    let other = foreign.defer(id).unwrap();
    let work = foreign
        .finish_deferred_in_order(work, |_| panic!("foreign delivery"))
        .err()
        .unwrap();
    let work = owner
        .finish_deferred_in_order(work, |_| panic!("out-of-order delivery"))
        .err()
        .unwrap();
    assert!(owner.apply(Event::Disconnect));
    assert_eq!(
        owner
            .finish_deferred_in_order(work, |_| panic!("late delivery"))
            .ok(),
        Some(None::<usize>)
    );
    assert_eq!(owner.lifecycle().inflight(), 1);
    assert!(!owner.apply(Event::PowerReleased));
    assert_eq!(owner.finish(first), Some(0));
    assert!(owner.apply(Event::PowerReleased));
    assert!(owner.apply(Event::Drained));
    assert_eq!(owner.lifecycle().phase(), Phase::Detached);
    assert_eq!(
        foreign.finish_deferred_in_order(other, |slot| slot).ok(),
        Some(Some(1))
    );
}

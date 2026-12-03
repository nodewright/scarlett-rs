use audio_core::{
    capture::CapturePacket, lifecycle::Event, requests::StreamIdentity, spsc::FrameEnds,
};
use std::sync::atomic::{AtomicU32, AtomicU64};

#[test]
fn losing_the_worker_token_is_not_proof_that_the_buffer_is_idle() {
    let mut identity = StreamIdentity::default();
    let mut owner = identity.requests::<1>();
    for event in [
        Event::Probe,
        Event::ProbeReady,
        Event::Prepare,
        Event::Start,
    ] {
        assert!(owner.apply(event));
    }
    let id = owner.reserve(0).unwrap();
    {
        let _lost_token = owner.defer(id).unwrap();
    }
    assert!(owner.finish(id).is_none());
    assert!(owner.reserve(0).is_none());
    assert!(owner.apply(Event::Stop));
    assert_eq!(owner.lifecycle().inflight(), 1);
    assert!(!owner.apply(Event::PowerReleased));
    assert!(!owner.apply(Event::Drained));
}

#[test]
fn unwind_from_final_cpu_use_does_not_orphan_the_worker_reservation() {
    let mut identity = StreamIdentity::default();
    let mut owner = identity.requests::<1>();
    for event in [
        Event::Probe,
        Event::ProbeReady,
        Event::Prepare,
        Event::Start,
    ] {
        assert!(owner.apply(event));
    }
    let id = owner.reserve(0).unwrap();
    let work = owner.defer(id).unwrap();
    let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = owner.finish_deferred(work, |_| panic!("final CPU use unwound"));
    }));
    assert!(failure.is_err());
    assert_eq!(
        owner.lifecycle().inflight(),
        0,
        "orphaned worker reservation after unwind"
    );
    assert!(owner.finish(id).is_none());
    assert!(owner.reserve(0).is_some());
}

#[test]
fn publish_returned_capture_only_if_running_at_the_workers_last_use() {
    for close in [
        None,
        Some(Event::Stop),
        Some(Event::Suspend),
        Some(Event::Xrun),
        Some(Event::Disconnect),
    ] {
        let mut identity = StreamIdentity::default();
        let mut owner = identity.requests::<2>();
        for event in [
            Event::Probe,
            Event::ProbeReady,
            Event::Prepare,
            Event::Start,
        ] {
            assert!(owner.apply(event));
        }
        let first = owner.reserve(0).unwrap();
        let second = owner.reserve(1).unwrap();
        let work = owner.defer(first).unwrap();
        assert!(owner.reserve(0).is_none());
        assert!(owner.defer(first).is_none());
        if let Some(close) = close {
            assert!(owner.apply(close));
        }
        // A second giveback can arrive after stop. Hand it off and drain it
        // first, but neither a callback copy nor this worker can release slot 0.
        let last = owner.defer(second).unwrap();
        assert_eq!(owner.finish(second), None);
        assert_eq!(
            owner.finish_deferred(last, |s| s).ok(),
            Some(close.is_none().then_some(1))
        );
        assert_eq!(owner.lifecycle().inflight(), 1);
        assert!(!owner.apply(Event::PowerReleased));

        let (mut head, mut tail) = (AtomicU32::new(0), AtomicU32::new(0));
        let mut cells = [AtomicU64::new(0)];
        let mut fifo = FrameEnds::start(&mut head, &mut tail, &mut cells, u32::MAX).unwrap();
        let packet = CapturePacket {
            offset: 1,
            requested_length: 8,
            actual_length: 8,
            status: 0,
        };
        let transfer = [90, 1, 2, 3, 4, 5, 6, 7, 8];
        let result = owner.finish_deferred(work, |slot| {
            assert_eq!(slot, 0);
            assert_eq!(
                packet.publish_solo(&transfer, 8, &mut fifo.producer),
                Some(8)
            );
        });
        assert_eq!(result.ok(), Some(close.is_none().then_some(())));
        let mut read = [[0; 8]];
        assert_eq!(fifo.consumer.try_read(&mut read), close.is_none());
        if close.is_none() {
            assert_eq!(read, [[1, 2, 3, 4, 5, 6, 7, 8]]);
            assert!(owner.reserve(0).is_some());
        } else {
            assert_eq!(read, [[0; 8]]);
            assert!(owner.apply(Event::PowerReleased));
            assert!(owner.apply(Event::Drained));
        }
    }
}

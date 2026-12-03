use audio_core::{
    lifecycle::{Event, Phase},
    requests::{RequestOwner, StreamIdentity},
};

fn start<const N: usize>(owner: &mut RequestOwner<'_, N>) {
    for event in [
        Event::Probe,
        Event::ProbeReady,
        Event::Prepare,
        Event::Start,
    ] {
        assert!(owner.apply(event));
    }
}

#[test]
fn closed_admission_keeps_live_slots_until_callbacks_finish() {
    for close in [Event::Stop, Event::Suspend, Event::Xrun, Event::Disconnect] {
        let mut identity = StreamIdentity::default();
        let mut owner = identity.requests::<6>();
        assert!(owner.reserve(0).is_none());
        start(&mut owner);
        assert!(owner.reserve(usize::MAX).is_none());
        assert!(!owner.apply(Event::Submit));
        let ids: [_; 6] = core::array::from_fn(|index| owner.reserve(index).unwrap());
        assert!(owner.apply(close));
        for id in ids.into_iter().rev() {
            assert!(!owner.apply(Event::PowerReleased));
            let slot = owner.finish(id).unwrap();
            assert!(owner.finish(id).is_none());
            assert!(owner.reserve(slot).is_none());
        }
        assert!(!owner.apply(Event::Drained));
        assert!(owner.apply(Event::PowerReleased));
        assert!(owner.apply(Event::Drained));
        let target = match close {
            Event::Suspend => Phase::Suspended,
            Event::Disconnect => Phase::Detached,
            _ => Phase::Idle,
        };
        assert_eq!(owner.lifecycle().phase(), target);
    }
}

#[test]
fn refused_usb_submit_rolls_back_its_request_without_consuming_playback() {
    use audio_core::{
        SoloPlaybackClock,
        packing::UrbPacking,
        playback_submission::{PlaybackSubmitError, SoloPlaybackStream},
        spsc::FrameEnds,
    };
    use std::sync::atomic::{AtomicU32, AtomicU64};

    let mut identity = StreamIdentity::default();
    let mut owner = identity.requests::<1>();
    start(&mut owner);
    let (mut head, mut tail) = (AtomicU32::new(0), AtomicU32::new(0));
    let mut slots = [const { AtomicU64::new(0) }; 6];
    let mut ends = FrameEnds::start(&mut head, &mut tail, &mut slots, 0).unwrap();
    assert!(ends.producer.try_write(&[[17; 8]; 6]));
    let mut stream = SoloPlaybackStream::with_consumer(
        SoloPlaybackClock::new(48_000, 48).unwrap(),
        ends.consumer,
        UrbPacking::One,
    );
    let mut buffer = [[0; 8]; 6];
    assert_eq!(
        stream.submit_queued(&mut buffer, |_, data| {
            let id = owner.reserve(0).unwrap();
            assert_eq!(owner.lifecycle().inflight(), 1);
            assert_eq!(data, &[[17; 8]; 6]);
            assert_eq!(owner.finish(id), Some(0)); // USB refused; no callback will follow.
            Err("refused")
        }),
        Err(PlaybackSubmitError::Backend("refused"))
    );
    assert_eq!(owner.lifecycle().inflight(), 0);
    assert!(!ends.producer.try_write(&[[99; 8]]));

    let mut callback = None;
    stream
        .submit_queued(&mut buffer, |_, data| {
            callback = owner.reserve(0);
            assert!(callback.is_some());
            assert_eq!(data, &[[17; 8]; 6]);
            Ok::<(), ()>(())
        })
        .unwrap();
    assert!(ends.producer.try_write(&[[99; 8]; 6]));
    assert!(owner.apply(Event::Stop));
    assert!(!owner.apply(Event::PowerReleased));
    assert_eq!(owner.finish(callback.unwrap()), Some(0));
    assert!(owner.apply(Event::PowerReleased));
    assert!(!ends.producer.try_write(&[[100; 8]])); // Giveback consumes no second prefix.
}

#[test]
fn count_saturation_leaves_the_last_free_slot_available() {
    // The test deliberately constructs a much larger pool than a Solo stream.
    // Keep the 65,536-slot array off the ordinary test thread's small stack.
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            const SLOTS: usize = u16::MAX as usize + 1;
            let mut identity = StreamIdentity::default();
            let mut owner = identity.requests::<SLOTS>();
            start(&mut owner);
            let first = owner.reserve(0).unwrap();
            for slot in 1..SLOTS - 1 {
                assert!(owner.reserve(slot).is_some());
            }
            assert_eq!(owner.lifecycle().inflight(), u16::MAX);
            assert!(owner.reserve(SLOTS - 1).is_none());
            let successor = owner
                .reserve_successor(first)
                .ok()
                .flatten()
                .expect("matching giveback makes room even at the count limit");
            assert_eq!(owner.lifecycle().inflight(), u16::MAX);
            assert!(owner.finish(first).is_none());
            assert!(owner.reserve(SLOTS - 1).is_none());
            assert_eq!(owner.finish(successor), Some(0));
            assert!(owner.reserve(SLOTS - 1).is_some());
            assert_eq!(owner.lifecycle().inflight(), u16::MAX);
        })
        .unwrap()
        .join()
        .unwrap();
}

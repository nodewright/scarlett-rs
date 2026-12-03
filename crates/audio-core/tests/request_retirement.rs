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
fn late_or_foreign_completions_cannot_retire_a_reused_slot() {
    let mut device = StreamIdentity::default();
    let mut stream = device.requests::<2>();
    start(&mut stream);
    let first = stream.reserve(0).unwrap();
    let last = stream.reserve(1).unwrap();
    assert_eq!(stream.finish(last), Some(1));
    let reused = stream.reserve(1).unwrap();
    assert_eq!(
        stream.finish(last),
        None,
        "a late completion must not retire the new transfer in the same slot"
    );
    assert!(stream.reserve(1).is_none());
    assert!(stream.reserve(2).is_none());
    assert!(stream.apply(Event::Xrun));
    assert!(stream.reserve(0).is_none());
    assert!(stream.apply(Event::Disconnect));
    assert!(!stream.apply(Event::Submit));
    assert!(!stream.apply(Event::Retire));

    let mut replug = StreamIdentity::default();
    let mut next = replug.requests::<2>();
    start(&mut next);
    let other = next.reserve(0).unwrap();
    assert_eq!(next.finish(first), None);
    assert_eq!(stream.finish(other), None);
    assert_eq!(next.lifecycle().inflight(), 1);
    assert_eq!(stream.lifecycle().inflight(), 2);
    assert_eq!(stream.finish(reused), Some(1));
    assert!(!stream.apply(Event::PowerReleased));
    assert!(!stream.apply(Event::Drained));
    assert_eq!(stream.finish(first), Some(0));
    assert_eq!(stream.finish(first), None);
    assert!(stream.apply(Event::PowerReleased));
    assert!(stream.apply(Event::Drained));
    assert_eq!(stream.lifecycle().phase(), Phase::Detached);
    assert_eq!(next.finish(other), Some(0));
}

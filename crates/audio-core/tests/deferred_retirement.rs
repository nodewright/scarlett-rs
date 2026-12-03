use audio_core::{
    lifecycle::{Event, Phase},
    requests::{RequestOwner, StreamIdentity},
};

fn start(owner: &mut RequestOwner<'_, 1>) {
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
fn callback_copy_cannot_retire_a_deferred_reader_during_disconnect() {
    let mut device = StreamIdentity::default();
    let mut owner = device.requests::<1>();
    start(&mut owner);
    let id = owner.reserve(0).unwrap();
    let work = owner.defer(id).unwrap();
    assert!(owner.apply(Event::Disconnect));
    assert_eq!(
        owner.finish(id),
        None,
        "giveback must not release a slot retained by a deferred reader"
    );
    assert!(owner.defer(id).is_none());
    assert_eq!(owner.lifecycle().inflight(), 1);
    assert!(!owner.apply(Event::PowerReleased));
    assert!(!owner.apply(Event::Drained));

    let mut replacement = StreamIdentity::default();
    let mut replug = replacement.requests::<1>();
    start(&mut replug);
    let other = replug.reserve(0).unwrap();
    let other_work = replug.defer(other).unwrap();
    let work = replug
        .finish_deferred(work, |_| panic!("foreign delivery"))
        .err()
        .unwrap();
    assert_eq!(replug.lifecycle().inflight(), 1);
    assert_eq!(
        owner
            .finish_deferred(work, |_| panic!("late delivery"))
            .ok(),
        Some(None::<usize>)
    );
    assert!(owner.apply(Event::PowerReleased));
    assert!(owner.apply(Event::Drained));
    assert_eq!(owner.lifecycle().phase(), Phase::Detached);
    assert_eq!(
        replug.finish_deferred(other_work, |slot| slot).ok(),
        Some(Some(0))
    );
    assert_eq!(replug.lifecycle().inflight(), 0);
    assert!(replug.reserve(0).is_some());
}

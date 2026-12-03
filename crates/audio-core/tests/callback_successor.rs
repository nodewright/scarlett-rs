use audio_core::{
    lifecycle::Event,
    requests::{RequestOwner, StreamIdentity},
};

fn start(owner: &mut RequestOwner<'_, 2>) {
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
fn running_giveback_reserves_a_fresh_successor_before_releasing_the_owner() {
    let mut identity = StreamIdentity::default();
    let mut owner = identity.requests::<2>();
    start(&mut owner);
    let other = owner.reserve(0).unwrap();
    let first = owner.reserve(1).unwrap();
    let second = owner
        .reserve_successor(first)
        .ok()
        .flatten()
        .expect("running giveback must reserve its successor in the same decision");
    assert_eq!(owner.lifecycle().inflight(), 2);
    assert!(owner.reserve(1).is_none());
    assert!(owner.reserve_successor(first).is_err());
    assert!(owner.finish(first).is_none());

    // The second submit was refused. No callback is owed; roll it back once.
    assert_eq!(owner.finish(second), Some(1));
    assert!(owner.reserve_successor(second).is_err()); // now an empty slot
    assert!(owner.reserve_successor(first).is_err());
    assert_eq!(owner.lifecycle().inflight(), 1);
    assert_eq!(owner.finish(other), Some(0));
    assert_eq!(owner.lifecycle().inflight(), 0);
}

#[test]
fn closure_on_either_side_of_the_callback_decision_drains_the_matching_generation() {
    for close in [Event::Stop, Event::Xrun, Event::Suspend, Event::Disconnect] {
        for close_first in [true, false] {
            let mut identity = StreamIdentity::default();
            let mut owner = identity.requests::<2>();
            start(&mut owner);
            let first = owner.reserve(0).unwrap();
            let live = if close_first {
                first
            } else {
                owner.reserve_successor(first).ok().flatten().unwrap()
            };
            assert!(owner.apply(close));
            assert!(!owner.apply(Event::PowerReleased));
            assert!(matches!(owner.reserve_successor(live), Ok(None)));
            assert!(owner.reserve_successor(live).is_err());
            assert!(owner.finish(first).is_none());
            assert!(owner.apply(Event::PowerReleased));
            assert!(owner.apply(Event::Drained));
        }
    }
}

#[test]
fn worker_held_and_foreign_callbacks_cannot_request_a_replacement() {
    let mut a = StreamIdentity::default();
    let mut b = StreamIdentity::default();
    let mut owner = a.requests::<2>();
    let mut foreign = b.requests::<2>();
    start(&mut owner);
    start(&mut foreign);
    let id = owner.reserve(1).unwrap();
    let other_id = foreign.reserve(1).unwrap();
    let Err(returned) = owner.reserve_successor(other_id) else {
        panic!("same index and serial on different streams");
    };
    assert_eq!(foreign.finish(returned), Some(1));
    let work = owner.defer(id).unwrap();
    assert!(owner.reserve_successor(id).is_err());
    assert_eq!(owner.lifecycle().inflight(), 1);
    assert_eq!(owner.finish_deferred(work, |slot| slot).ok(), Some(Some(1)));
    assert_eq!(owner.lifecycle().inflight(), 0);
}

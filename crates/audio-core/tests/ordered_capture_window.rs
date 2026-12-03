use audio_core::{lifecycle::Event, requests::StreamIdentity};

#[test]
fn matching_slot_and_serial_on_another_stream_cannot_publish() {
    let (mut a, mut b) = (StreamIdentity::default(), StreamIdentity::default());
    let (mut first, mut other) = (a.requests::<1>(), b.requests::<1>());
    for owner in [&mut first, &mut other] {
        for event in [
            Event::Probe,
            Event::ProbeReady,
            Event::Prepare,
            Event::Start,
        ] {
            assert!(owner.apply(event));
        }
    }
    let first_id = first.reserve(0).unwrap();
    let other_id = other.reserve(0).unwrap();
    let first_work = first.defer(first_id).unwrap();
    let other_work = other.defer(other_id).unwrap();
    let intact = other
        .finish_deferred_in_order(first_work, |slot| slot)
        .expect_err("equal slot and serial must still match the stream identity");
    assert_eq!(other.lifecycle().inflight(), 1);
    assert_eq!(
        first.finish_deferred_in_order(intact, |slot| slot).ok(),
        Some(Some(0))
    );
    assert_eq!(
        other.finish_deferred_in_order(other_work, |slot| slot).ok(),
        Some(Some(0))
    );
}

#[test]
fn six_reservations_deliver_in_stream_order_despite_a_refused_middle_submit() {
    let mut identity = StreamIdentity::default();
    let mut owner = identity.requests::<6>();
    for event in [
        Event::Probe,
        Event::ProbeReady,
        Event::Prepare,
        Event::Start,
    ] {
        assert!(owner.apply(event));
    }
    let slots = [5, 1, 4, 0, 3, 2];
    let ids = slots.map(|slot| owner.reserve(slot).unwrap());
    // Submission 2 is refused. Hold its slot until the refusal is accounted for.
    let mut ready = [const { None }; 6];
    let mut delivered = Vec::new();
    for i in [5, 4, 3, 1, 0] {
        let token = owner.defer(ids[i]).unwrap();
        ready[i] = owner
            .finish_deferred_in_order(token, |slot| delivered.push(slot))
            .err();
    }
    assert_eq!(delivered, [5]);
    let second = ready[1].take().unwrap();
    assert!(
        owner
            .finish_deferred_in_order(second, |slot| delivered.push(slot))
            .is_ok()
    );
    let fourth = ready[3].take().unwrap();
    ready[3] = Some(
        owner
            .finish_deferred_in_order(fourth, |slot| delivered.push(slot))
            .expect_err("unresolved middle slot"),
    );
    assert_eq!(owner.finish(ids[2]), Some(4));
    // All callbacks have already run. Retry the retained work on retirement.
    for token in ready.into_iter().flatten() {
        assert!(
            owner
                .finish_deferred_in_order(token, |slot| delivered.push(slot))
                .is_ok()
        );
    }
    assert_eq!(delivered, [5, 1, 0, 3, 2]);
    assert_eq!(owner.lifecycle().inflight(), 0);
}

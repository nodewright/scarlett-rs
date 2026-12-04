use audio_core::lifecycle::Event;
use audio_core::packing::UrbPacking;
use audio_core::requests::{
    RequestOwner, StreamIdentity,
    tuning::{TuningError, apply_solo_tuning},
};
use audio_proto::setter::StreamTuning;

fn idle(owner: &mut RequestOwner<'_, 6>) {
    assert!(owner.apply(Event::Probe));
    assert!(owner.apply(Event::ProbeReady));
}

fn start(owner: &mut RequestOwner<'_, 6>) {
    assert!(owner.apply(Event::Prepare));
    assert!(owner.apply(Event::Start));
}

#[test]
fn each_direction_enforces_its_selected_depth_even_with_free_physical_slots() {
    for group in [1, 2, 4] {
        for depth in [4, 5, 6] {
            let mut rx = StreamIdentity::default();
            let mut tx = StreamIdentity::default();
            let mut capture = rx.requests::<6>();
            let mut playback = tx.requests::<6>();
            idle(&mut capture);
            idle(&mut playback);
            let mut packing = UrbPacking::One;
            let wire = StreamTuning::new(group, depth).unwrap();
            assert_eq!(
                apply_solo_tuning(wire.as_bytes(), &mut packing, &mut capture, &mut playback),
                Ok(())
            );
            assert_eq!(u32::from(packing.microframes()), group);
            start(&mut capture);
            start(&mut playback);
            // Fill both directions concurrently, starting at the highest slot:
            // depth limits the count, not the set of usable slot indices.
            let mut rx_ids = Vec::new();
            let mut tx_ids = Vec::new();
            for slot in (0..6).rev().take(depth as usize) {
                rx_ids.push(capture.reserve(slot).unwrap());
                tx_ids.push(playback.reserve(slot).unwrap());
            }
            let id = rx_ids.pop().unwrap();
            let deferred = capture.defer(id).unwrap();
            assert!(
                capture.reserve(0).is_none(),
                "a worker-held capture still counts toward the selected depth"
            );
            assert!(
                playback.reserve(0).is_none(),
                "playback must enforce its own full queue"
            );
            assert_eq!(
                capture.finish_deferred(deferred, |_| ()).ok(),
                Some(Some(()))
            );
            assert!(capture.reserve(0).is_some());
            let tx_id = tx_ids.pop().unwrap();
            let replacement = playback.reserve_successor(tx_id).ok().flatten().unwrap();
            assert_eq!(u32::from(playback.lifecycle().inflight()), depth);
            assert!(playback.finish(tx_id).is_none());
            assert!(playback.finish(replacement).is_some());
        }
    }
}

#[test]
fn playback_prepare_blocks_the_entire_duplex_tuning_change() {
    let mut rx = StreamIdentity::default();
    let mut tx = StreamIdentity::default();
    let mut capture = rx.requests::<6>();
    let mut playback = tx.requests::<6>();
    idle(&mut capture);
    idle(&mut playback);
    let mut packing = UrbPacking::One;
    let old = StreamTuning::new(2, 4).unwrap();
    let new = StreamTuning::new(4, 6).unwrap();
    assert_eq!(
        apply_solo_tuning(old.as_bytes(), &mut packing, &mut capture, &mut playback),
        Ok(())
    );
    assert!(playback.apply(Event::Prepare));
    assert_eq!(
        apply_solo_tuning(new.as_bytes(), &mut packing, &mut capture, &mut playback),
        Err(TuningError::NotIdle),
        "preparing either direction must close duplex tuning"
    );
    assert_eq!(packing, UrbPacking::Two);
    start(&mut capture);
    assert!(playback.apply(Event::Start));
    for owner in [&mut capture, &mut playback] {
        for slot in 0..4 {
            assert!(owner.reserve(slot).is_some());
        }
        assert!(owner.reserve(4).is_none());
    }
}

use audio_core::lifecycle::Event;
use audio_core::packing::UrbPacking;
use audio_core::requests::{
    StreamIdentity,
    tuning::{TuningError, apply_solo_tuning},
};
use audio_proto::setter::StreamTuning;

#[test]
fn malformed_disconnected_and_busy_requests_leave_the_applied_pair_intact() {
    let mut rx = StreamIdentity::default();
    let mut tx = StreamIdentity::default();
    let mut capture = rx.requests();
    let mut playback = tx.requests();
    let mut packing = UrbPacking::One;
    let new = StreamTuning::new(4, 6).unwrap();
    assert_eq!(
        apply_solo_tuning(new.as_bytes(), &mut packing, &mut capture, &mut playback),
        Err(TuningError::Disconnected)
    );
    for owner in [&mut capture, &mut playback] {
        assert!(owner.apply(Event::Probe));
        assert!(owner.apply(Event::ProbeReady));
    }
    let old = StreamTuning::new(2, 4).unwrap();
    assert_eq!(
        apply_solo_tuning(old.as_bytes(), &mut packing, &mut capture, &mut playback),
        Ok(())
    );
    let mut flags = [0; 16];
    flags.copy_from_slice(new.as_bytes());
    flags[8] = 1;
    for bad in [&flags[..], &new.as_bytes()[..15], &[0; 17]] {
        assert_eq!(
            apply_solo_tuning(bad, &mut packing, &mut capture, &mut playback),
            Err(TuningError::InvalidPayload)
        );
    }
    assert!(capture.apply(Event::Prepare));
    assert_eq!(
        apply_solo_tuning(new.as_bytes(), &mut packing, &mut capture, &mut playback),
        Err(TuningError::NotIdle)
    );
    assert!(playback.apply(Event::Prepare));
    for owner in [&mut capture, &mut playback] {
        assert!(owner.apply(Event::Start));
        for slot in 0..4 {
            assert!(owner.reserve(slot).is_some());
        }
        assert!(owner.reserve(4).is_none());
    }
    assert!(playback.apply(Event::Disconnect));
    assert_eq!(
        apply_solo_tuning(new.as_bytes(), &mut packing, &mut capture, &mut playback),
        Err(TuningError::Disconnected)
    );
    assert_eq!(packing, UrbPacking::Two);
    assert_eq!(capture.lifecycle().inflight(), 4);
    assert_eq!(playback.lifecycle().inflight(), 4);
}

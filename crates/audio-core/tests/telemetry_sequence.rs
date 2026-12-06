use audio_core::telemetry_sequence::Publication::{Detach, Reset, Sample};
use audio_proto::telemetry_page::{DriverState, TelemetryMetrics, TelemetryPage};
use audio_proto::telemetry_read::StableTelemetry;

#[test]
fn last_live_publication_leaves_room_for_the_final_detached_image() {
    let live = Reset.next(u64::MAX - 5, u64::MAX - 1).unwrap();
    assert_eq!(
        (live.writing, live.stable, live.epoch),
        (u64::MAX - 4, u64::MAX - 3, u64::MAX)
    );
    let mut page = TelemetryPage {
        bytes: [0xa5; 4096],
    };
    let metrics = TelemetryMetrics::default();
    assert!(page.encode(live.stable, live.epoch, DriverState::Idle, &metrics));
    assert_eq!(
        Sample.next(live.stable, live.epoch),
        None,
        "leave one even generation for Detached"
    );
    assert!(Reset.next(live.stable, 0).is_none());
    let last = Detach.next(live.stable, live.epoch).unwrap();
    assert_eq!(
        (last.writing, last.stable, last.epoch),
        (u64::MAX - 2, u64::MAX - 1, live.epoch)
    );
    assert!(page.encode(last.stable, last.epoch, DriverState::Detached, &metrics));
    assert!(StableTelemetry::from_copy(live.stable, &page.bytes, last.stable).is_none());
    assert!(StableTelemetry::from_copy(last.writing, &page.bytes, last.writing).is_none());
    let detached = StableTelemetry::from_copy(last.stable, &page.bytes, last.stable).unwrap();
    assert_eq!(detached.driver_state_code(), 0);
    assert_eq!(detached.reset_epoch(), u64::MAX);
    for next in [Sample, Reset, Detach] {
        assert!(next.next(last.stable, 0).is_none());
        assert!(next.next(1, 0).is_none());
    }
    assert!(Reset.next(0, u64::MAX).is_none());
    assert_eq!(Sample.next(0, u64::MAX).unwrap().epoch, u64::MAX);
    assert_eq!(Reset.next(2, 0).unwrap().epoch, 1);
}

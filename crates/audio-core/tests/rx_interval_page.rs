use audio_core::rx_jitter::RxJitterHistogram;
use audio_proto::{
    telemetry_page::{DriverState, RxIntervals, TelemetryMetrics, TelemetryPage},
    telemetry_read::StableTelemetry,
};
use core::num::NonZeroU64;

#[test]
fn publish_full_width_mean_and_clear_validity_for_an_incomplete_epoch() {
    let mut rx = RxJitterHistogram::default();
    rx.record(0, None);
    rx.record(0, None);
    rx.record(u64::MAX, None);
    let mut page = TelemetryPage {
        bytes: [0xab; 4096],
    };
    let mut publish = |rx: &RxJitterHistogram, generation, epoch| {
        let metrics = TelemetryMetrics {
            intervals: rx.intervals(),
            ..Default::default()
        };
        assert!(page.encode(generation, epoch, DriverState::Running, &metrics));
        StableTelemetry::from_copy(generation, &page.bytes, generation)
            .unwrap()
            .rx_intervals()
    };
    assert_eq!(
        publish(&rx, 2, 0),
        Some(RxIntervals {
            last: u64::MAX,
            min: 0,
            max: u64::MAX,
            mean: u64::MAX / 2
        })
    );
    // Disjoint malformed clock segments can exhaust the total. Histogram
    // observations that have a known schedule still have their own validity.
    rx.break_sequence();
    rx.record(0, None);
    assert_eq!(rx.record(1, NonZeroU64::new(1)), Some(0));
    assert_eq!(publish(&rx, 4, 0), None);
    rx.record(1, None);
    assert_eq!(publish(&rx, 6, 0), None);
    rx.reset();
    rx.record(9, None);
    rx.record(9, None);
    assert_eq!(
        publish(&rx, 8, 1),
        Some(RxIntervals {
            last: 0,
            min: 0,
            max: 0,
            mean: 0
        })
    );
}

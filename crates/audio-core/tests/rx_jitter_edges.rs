use audio_core::rx_jitter::RxJitterHistogram;
use audio_proto::telemetry::RX_JITTER_LOWER_NS;
use core::num::NonZeroU64;

#[test]
fn v1_edges_are_lower_inclusive_and_the_final_bin_is_unbounded() {
    let edges = [
        0, 5_000, 10_000, 15_000, 20_000, 30_000, 40_000, 60_000, 80_000, 100_000, 125_000,
        160_000, 200_000, 250_000, 375_000, 500_000,
    ];
    assert_eq!(RX_JITTER_LOWER_NS, edges);
    let scheduled = 1_000_000;
    for (i, &edge) in edges.iter().enumerate().skip(1) {
        for (deviation, bin) in [(edge - 1, i - 1), (edge, i), (edge + 1, i)] {
            for measured in [scheduled - deviation, scheduled + deviation] {
                let mut h = RxJitterHistogram::default();
                assert_eq!(h.record(0, None), None);
                assert_eq!(h.record(measured, NonZeroU64::new(scheduled)), Some(bin));
                assert_eq!(h.counts()[bin], 1);
                assert_eq!(h.counts().iter().sum::<u64>(), 1);
            }
        }
    }
    let mut h = RxJitterHistogram::default();
    assert_eq!(h.record(0, None), None);
    assert_eq!(h.record(0, NonZeroU64::new(u64::MAX)), Some(15));
    assert_eq!(h.record(u64::MAX, NonZeroU64::new(1)), Some(15));
    assert_eq!(h.counts()[15], 2);
}

#[test]
fn missing_schedule_and_regressing_time_do_not_count_as_zero_jitter() {
    let mut h = RxJitterHistogram::default();
    let scheduled = NonZeroU64::new(125_000);
    assert_eq!(h.record(1_000_000, scheduled), None);
    assert_eq!(h.record(3_000_000, None), None);
    assert_eq!(h.counts(), &[0; 16]);
    // This interval has its own known predecessor after the gap.
    assert_eq!(h.record(3_125_000, scheduled), Some(0));
    assert_eq!(h.record(3_120_000, scheduled), None);
    assert_eq!(h.record(3_250_000, scheduled), None);
    assert_eq!(h.record(3_375_000, scheduled), Some(0));
    assert_eq!(h.counts()[0], 2);
    assert_eq!(h.counts().iter().sum::<u64>(), 2);
}

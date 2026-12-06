use audio_core::rx_jitter::RxJitterHistogram;
use audio_proto::telemetry_page::RxIntervals;
use core::num::NonZeroU64;

#[test]
fn interval_group_keeps_unscheduled_pairs_and_cuts_stream_and_epoch_boundaries() {
    let mut rx = RxJitterHistogram::default();
    assert_eq!(rx.record(100, None), None);
    assert_eq!(rx.intervals(), None);
    assert_eq!(rx.record(109, None), None);
    let first = RxIntervals {
        last: 9,
        min: 9,
        max: 9,
        mean: 9,
    };
    assert_eq!(
        rx.intervals(),
        Some(first),
        "consecutive completions have an interval even without a known schedule"
    );
    assert_eq!(rx.counts(), &[0; 16]);

    rx.break_sequence();
    assert_eq!(rx.record(900, None), None);
    assert_eq!(rx.intervals(), Some(first));
    assert_eq!(rx.record(900, NonZeroU64::new(1)), Some(0));
    let two = RxIntervals {
        last: 0,
        min: 0,
        max: 9,
        mean: 4,
    };
    assert_eq!(rx.intervals(), Some(two));
    // Neither the regressing timestamp nor the first good one forms a pair.
    assert_eq!(rx.record(700, None), None);
    assert_eq!(rx.record(1_000, None), None);
    assert_eq!(rx.intervals(), Some(two));
    assert_eq!(rx.record(1_013, None), None);
    assert_eq!(
        rx.intervals(),
        Some(RxIntervals {
            last: 13,
            min: 0,
            max: 13,
            mean: 7,
        })
    );
    rx.reset();
    assert_eq!(rx.record(u64::MAX, None), None);
    assert_eq!(rx.intervals(), None);
    assert_eq!(rx.counts(), &[0; 16]);
}

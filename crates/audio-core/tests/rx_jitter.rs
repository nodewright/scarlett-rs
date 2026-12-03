use audio_core::rx_jitter::RxJitterHistogram;
use core::num::NonZeroU64;

#[test]
fn grouped_completion_uses_the_contiguous_schedule_and_frozen_bins() {
    let mut histogram = RxJitterHistogram::default();
    let four_microframes = NonZeroU64::new(500_000);
    assert_eq!(histogram.record(1_000_000, four_microframes), None);
    // The host interval is 505 us for this group; only the 5 us deviation
    // goes in the histogram. This is not a single 125 us packet interval.
    assert_eq!(
        histogram.record(1_505_000, four_microframes),
        Some(1),
        "exactly 5 us of grouped completion jitter starts bin one"
    );
    assert_eq!(histogram.counts()[1], 1);
    histogram.break_sequence();
    assert_eq!(histogram.record(10_000_000, four_microframes), None);
    assert_eq!(histogram.record(10_500_000, four_microframes), Some(0));
    assert_eq!(histogram.counts()[0..2], [1, 1]);
    histogram.reset();
    assert_eq!(histogram.counts(), &[0; 16]);
    assert_eq!(histogram.record(11_000_000, four_microframes), None);
}

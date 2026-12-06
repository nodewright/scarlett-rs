//! Serialized host RX completion interval and jitter observations.
use audio_proto::telemetry::rx_jitter_bin;
use audio_proto::telemetry_page::RxIntervals;
use core::num::NonZeroU64;

mod intervals;
use intervals::IntervalTotals;

/// Epoch-local RX completion intervals and their known-schedule jitter histogram.
/// Use one owner per RX stream. Call [`Self::break_sequence`] at stop/start
/// and [`Self::reset`] when beginning a new reset epoch.
#[derive(Default)]
pub struct RxJitterHistogram {
    previous_ns: Option<u64>,
    counts: [u64; 16],
    intervals: IntervalTotals,
}

impl RxJitterHistogram {
    /// Return the consecutive RX completion interval group for this reset epoch.
    /// No complete pair, or an unrepresentable count or total, is unavailable.
    /// The mean is rounded down at observation time.
    #[must_use]
    pub fn intervals(&self) -> Option<RxIntervals> {
        self.intervals.snapshot()
    }

    /// Observe one completion on the host monotonic clock. The scheduled
    /// duration is for the whole interval ending here, if known and contiguous.
    /// Return the bin of a measured deviation, or `None` if no bin was counted.
    /// An unknown schedule skips the jitter bin only: the observed interval
    /// is still measured. A clock regression discards the predecessor entirely.
    pub fn record(
        &mut self,
        now_ns: u64,
        scheduled_elapsed_ns: Option<NonZeroU64>,
    ) -> Option<usize> {
        let previous = self.previous_ns.replace(now_ns)?;
        let Some(elapsed) = now_ns.checked_sub(previous) else {
            self.break_sequence();
            return None;
        };
        self.intervals.record(elapsed);
        let jitter = elapsed.abs_diff(scheduled_elapsed_ns?.get());
        let bin = rx_jitter_bin(jitter);
        self.counts[bin] = self.counts[bin].saturating_add(1);
        Some(bin)
    }

    /// Accumulated sample counts in v1 wire order.
    #[must_use]
    pub const fn counts(&self) -> &[u64; 16] {
        &self.counts
    }

    /// Forget the predecessor at a stream break without resetting epoch counts.
    pub fn break_sequence(&mut self) {
        self.previous_ns = None;
    }

    /// Start a new epoch with no predecessor or counts.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    // Independent v1 table in ns, with upper-exclusive boundaries.
    fn specified_bin(jitter: u128) -> usize {
        match jitter {
            0..5_000 => 0,
            5_000..10_000 => 1,
            10_000..15_000 => 2,
            15_000..20_000 => 3,
            20_000..30_000 => 4,
            30_000..40_000 => 5,
            40_000..60_000 => 6,
            60_000..80_000 => 7,
            80_000..100_000 => 8,
            100_000..125_000 => 9,
            125_000..160_000 => 10,
            160_000..200_000 => 11,
            200_000..250_000 => 12,
            250_000..375_000 => 13,
            375_000..500_000 => 14,
            _ => 15,
        }
    }

    #[kani::proof]
    fn jitter_counts_only_the_specified_bin_for_a_contiguous_interval() {
        let previous_ns: Option<u64> = kani::any();
        let now_ns: u64 = kani::any();
        let schedule = NonZeroU64::new(kani::any());
        let before: [u64; 16] = kani::any();
        let index: usize = kani::any();
        kani::assume(index < 16);
        let mut h = RxJitterHistogram {
            previous_ns,
            counts: before,
            ..Default::default()
        };
        let got = h.record(now_ns, schedule);
        let expected = match (previous_ns, schedule) {
            (Some(p), Some(s)) if now_ns >= p => {
                let elapsed = u128::from(now_ns) - u128::from(p);
                Some(specified_bin(elapsed.abs_diff(u128::from(s.get()))))
            }
            _ => None,
        };
        assert_eq!(got, expected);
        let increment = u128::from(expected == Some(index));
        assert_eq!(
            u128::from(h.counts()[index]),
            (u128::from(before[index]) + increment).min(u128::from(u64::MAX))
        );
        let regressed = previous_ns.is_some_and(|p| p > now_ns);
        assert_eq!(h.previous_ns, (!regressed).then_some(now_ns));
        kani::cover!(got == Some(0) && before[0] == u64::MAX);
        kani::cover!(got == Some(15) && index == 15 && before[15] == 0);
        kani::cover!(regressed && got.is_none());
        kani::cover!(schedule.is_none() && !regressed && previous_ns.is_some());
    }

    #[kani::proof]
    fn break_and_reset_do_not_bridge_rx_intervals() {
        let counts: [u64; 16] = kani::any();
        let previous_ns: Option<u64> = kani::any();
        let mut h = RxJitterHistogram {
            previous_ns,
            counts,
            ..Default::default()
        };
        let reset: bool = kani::any();
        if reset {
            h.reset();
        } else {
            h.break_sequence();
        }
        assert!(h.previous_ns.is_none());
        let now_ns = kani::any();
        assert_eq!(h.record(now_ns, NonZeroU64::new(kani::any())), None);
        assert_eq!(h.previous_ns, Some(now_ns));
        let index: usize = kani::any();
        kani::assume(index < 16);
        assert_eq!(h.counts()[index], if reset { 0 } else { counts[index] });
        kani::cover!(reset && counts[index] != 0);
        kani::cover!(!reset && counts[index] != 0);
    }
}

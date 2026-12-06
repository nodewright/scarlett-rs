use audio_proto::telemetry_page::RxIntervals;
use core::num::NonZeroU64;
#[cfg(creusot)]
use creusot_std::prelude::*;

/// Epoch totals for a serialized interval collector.
#[derive(core::default::Default)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) struct IntervalTotals {
    count: u64,
    sum: u64,
    last: u64,
    min: u64,
    max: u64,
    incomplete: bool,
}

impl IntervalTotals {
    /// Include one measured interval, or mark the epoch incomplete on exhaustion.
    pub(super) fn record(&mut self, ns: u64) {
        if self.incomplete {
            return;
        }
        let (Some(count), Some(sum)) = (self.count.checked_add(1), self.sum.checked_add(ns)) else {
            // A partial mean is not an observation for the entire reset epoch.
            self.incomplete = true;
            return;
        };
        self.min = if self.count == 0 {
            ns
        } else {
            self.min.min(ns)
        };
        self.max = self.max.max(ns);
        self.last = ns;
        self.count = count;
        self.sum = sum;
    }

    /// Return the complete v1 interval group, including the unsigned floor mean.
    #[must_use]
    #[cfg_attr(creusot, ensures(match result {
        None => self.incomplete || self.count@ == 0,
        Some(s) => !self.incomplete && self.count@ > 0 &&
            s.last == self.last && s.min == self.min && s.max == self.max &&
            s.mean@ == self.sum@ / self.count@,
    }))]
    pub(super) fn snapshot(&self) -> Option<RxIntervals> {
        if self.incomplete {
            return None;
        }
        let count = NonZeroU64::new(self.count)?;
        Some(RxIntervals {
            last: self.last,
            min: self.min,
            max: self.max,
            mean: self.sum / count,
        })
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::rx_jitter::RxJitterHistogram;

    #[kani::proof]
    fn interval_totals_advance_only_for_consecutive_epoch_pairs() {
        let reset: bool = kani::any();
        let cut: bool = kani::any();
        let previous: Option<u64> = kani::any();
        let now: u64 = kani::any();
        let prior: IntervalTotals = kani::any();
        // A fresh epoch starts with all-zero totals. Allow arbitrary nonempty
        // totals, including full counters, without requiring a bounded prefix.
        kani::assume(prior.count != 0 || (prior.sum == 0 && prior.max == 0));
        let pair = !reset && !cut && previous.is_some_and(|p| p <= now);
        let ns = if pair { now - previous.unwrap() } else { 0 };
        let count = u128::from(if reset { 0 } else { prior.count }) + u128::from(pair);
        let sum = u128::from(if reset { 0 } else { prior.sum }) + u128::from(ns);
        let exhausted = (!reset && prior.incomplete)
            || sum > u128::from(u64::MAX)
            || count > u128::from(u64::MAX);
        let last = if pair { ns } else { prior.last };
        let min = if pair && (prior.count == 0 || ns < prior.min) {
            ns
        } else {
            prior.min
        };
        let max = if pair && ns > prior.max {
            ns
        } else {
            prior.max
        };
        let mut rx = RxJitterHistogram {
            previous_ns: previous,
            intervals: prior,
            ..Default::default()
        };
        if reset {
            rx.reset();
        } else if cut {
            rx.break_sequence();
        }
        rx.record(now, NonZeroU64::new(kani::any()));
        assert_eq!(rx.intervals.incomplete, exhausted);
        if !exhausted {
            assert_eq!(u128::from(rx.intervals.count), count);
            assert_eq!(u128::from(rx.intervals.sum), sum);
        }
        if !exhausted && count != 0 {
            assert_eq!(rx.intervals.last, last);
            assert_eq!(rx.intervals.min, min);
            assert_eq!(rx.intervals.max, max);
            kani::cover!(pair && ns == 0 && sum == 0);
            kani::cover!(cut && last != 0);
        }
        kani::cover!(reset && count == 0);
        kani::cover!(sum > u128::from(u64::MAX) && count <= u128::from(u64::MAX));
        kani::cover!(count > u128::from(u64::MAX) && sum == 0);
    }

    #[kani::proof]
    fn interval_group_exposes_only_complete_nonempty_epoch_totals() {
        let rx = RxJitterHistogram {
            intervals: kani::any(),
            ..Default::default()
        };
        let totals = &rx.intervals;
        let group = rx.intervals();
        assert_eq!(group.is_some(), !totals.incomplete && totals.count != 0);
        if let Some(stats) = group {
            assert_eq!(
                (stats.last, stats.min, stats.max),
                (totals.last, totals.min, totals.max)
            );
            kani::cover!(totals.count == u64::MAX);
        }
        kani::cover!(totals.incomplete && totals.count != 0);
        kani::cover!(!totals.incomplete && totals.count == 0);
    }
}

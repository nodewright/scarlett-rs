//! Per-direction xrun accounting across telemetry resets.
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// One direction of one attachment. Keep this through prepare/recovery;
/// a new attachment starts with a new tally.
#[derive(Default)]
pub struct XrunTally {
    events: XrunEvents,
    retired: u64,
}

/// Input for independently established xrun transitions.
#[derive(Default)]
pub struct XrunEvents(AtomicU64);

/// Exclusive reset and sampling role. A reset of these numbers alone is
/// not a telemetry reset acknowledgement.
pub struct XrunPublisher<'a> {
    current: &'a AtomicU64,
    retired: &'a mut u64,
}

/// Counts from one observation of a direction's current epoch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct XrunCounts {
    /// Xruns since the most recent reset.
    pub epoch: u64,
    /// Xruns since attachment, including the observed current epoch.
    pub lifetime: u64,
}

impl XrunTally {
    /// Borrow the event input and the sole publisher without clearing counts.
    pub fn split(&mut self) -> (&XrunEvents, XrunPublisher<'_>) {
        (
            &self.events,
            XrunPublisher {
                current: &self.events.0,
                retired: &mut self.retired,
            },
        )
    }
}

impl XrunEvents {
    /// Record one actual transition, not each later I/O reporting `EPIPE`.
    pub fn record(&self) {
        let mut count = self.0.load(Relaxed);
        while let Some(next) = count.checked_add(1) {
            match self.0.compare_exchange(count, next, Relaxed, Relaxed) {
                Ok(_) => return,
                Err(observed) => count = observed,
            }
        }
    }
}

impl XrunPublisher<'_> {
    /// Retire the current epoch before assembling a page for the next one.
    pub fn reset(&mut self) {
        // A racing event lands on one side of this exchange. Relaxed ordering
        // suffices for counts; publishing the mapped image is a separate step.
        let removed = self.current.swap(0, Relaxed);
        *self.retired = self.retired.saturating_add(removed);
    }

    /// Sample the current count once for both reported fields.
    #[must_use]
    pub fn sample(&self) -> XrunCounts {
        let epoch = self.current.load(Relaxed);
        XrunCounts {
            epoch,
            lifetime: self.retired.saturating_add(epoch),
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    // Cover both linearized orders of one record and one reset. No threads
    // are spawned here; this is a full-width arithmetic/transition check.
    #[kani::proof]
    #[kani::unwind(2)]
    fn reset_retires_the_actual_epoch_and_keeps_counting_after_saturation() {
        let current: u64 = kani::any();
        let retired: u64 = kani::any();
        let before_reset: bool = kani::any();
        let mut tally = XrunTally {
            events: XrunEvents(AtomicU64::new(current)),
            retired,
        };
        let (events, mut publisher) = tally.split();
        let cap = u128::from(u64::MAX);
        let initial = u128::from(current) + u128::from(retired);
        if before_reset {
            events.record();
        }
        let prior = publisher.sample();
        assert_eq!(
            u128::from(prior.epoch),
            (u128::from(current) + u128::from(before_reset)).min(cap)
        );
        assert_eq!(
            u128::from(prior.lifetime),
            (initial + u128::from(before_reset)).min(cap)
        );
        publisher.reset();
        if !before_reset {
            events.record();
        }
        let after = publisher.sample();
        assert_eq!(after.epoch, u64::from(!before_reset));
        assert_eq!(u128::from(after.lifetime), (initial + 1).min(cap));
        publisher.reset();
        let again = publisher.sample();
        assert_eq!(again.epoch, 0);
        assert_eq!(again.lifetime, after.lifetime);
        kani::cover!(before_reset && current == u64::MAX);
        kani::cover!(before_reset && initial < cap && after.epoch == 0);
        kani::cover!(!before_reset && initial < cap && after.epoch == 1);
        kani::cover!(!before_reset && initial >= cap && after.epoch == 1);
    }
}

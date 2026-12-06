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
        let _ = self.0.fetch_update(Relaxed, Relaxed, |n| n.checked_add(1));
    }
}

impl XrunPublisher<'_> {
    /// Retire the current epoch before assembling a page for the next one.
    pub fn reset(&mut self) {
        self.current.store(0, Relaxed);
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

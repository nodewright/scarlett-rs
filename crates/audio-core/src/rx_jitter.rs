//! Serialized host RX completion jitter observations.
use core::num::NonZeroU64;

/// Epoch-local histogram of absolute deviations from a known contiguous schedule.
#[derive(Default)]
pub struct RxJitterHistogram {
    counts: [u64; 16],
}

impl RxJitterHistogram {
    /// Observe one completion on the host monotonic clock. The scheduled
    /// duration is for the whole interval ending here, if known and contiguous.
    /// Return the bin of a measured deviation, or `None` for no sample.
    pub fn record(&mut self, _: u64, _: Option<NonZeroU64>) -> Option<usize> {
        None
    }

    /// Accumulated sample counts in v1 wire order.
    #[must_use]
    pub const fn counts(&self) -> &[u64; 16] {
        &self.counts
    }

    /// Forget the predecessor at a stream break without resetting epoch counts.
    pub fn break_sequence(&mut self) {}

    /// Start a new epoch with no predecessor or counts.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

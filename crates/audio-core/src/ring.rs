//! Whole-packet write geometry for a single-producer, single-consumer frame ring.

use core::ops::Range;

/// The producer's logical and physical positions. Advance them together: after
/// a `u32` wrap, `sequence % capacity` need not address the correct slot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProducerCursor {
    /// Sequence of the next frame to write, modulo 2³².
    pub sequence: u32,
    /// Physical slot for that frame.
    pub slot: u32,
}

/// Disjoint frame ranges in FIFO write order and the cursor after the whole write.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WritePlan {
    /// Range starting at the producer's current slot, up to the allocation end.
    pub first: Range<u32>,
    /// Remaining frames at the start of the allocation; empty unless the write wraps.
    pub second: Range<u32>,
    /// Next producer position. Publish its sequence only after both ranges are initialized.
    pub next: ProducerCursor,
}

impl ProducerCursor {
    /// Plan all `frames` using the observed consumer `head` and usable frame
    /// `capacity`. Invalid geometry or insufficient space returns `None`.
    /// The caller owns the producer cursor and must obtain the consumer
    /// position from the same ring. A plan does not grant access to storage.
    #[must_use]
    pub fn plan_write(self, _head: u32, _capacity: u32, _frames: u32) -> Option<WritePlan> {
        None
    }
}

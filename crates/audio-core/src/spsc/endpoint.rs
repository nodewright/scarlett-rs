use super::{FrameSlot, SequenceCell};
use crate::ring::{ConsumerCursor, ProducerCursor};

/// A directional handle. Moving it transfers the role; operations require
/// exclusive access to that handle.
pub struct Endpoint<'a, I, S, C> {
    head: &'a I,
    tail: &'a I,
    slots: &'a [S],
    capacity: u32,
    cursor: C,
}

impl<'a, I, S, C> Endpoint<'a, I, S, C> {
    pub(super) fn new(head: &'a I, tail: &'a I, slots: &'a [S], capacity: u32, cursor: C) -> Self {
        Self {
            head,
            tail,
            slots,
            capacity,
            cursor,
        }
    }
}

impl<I: SequenceCell, S: FrameSlot> Endpoint<'_, I, S, ProducerCursor> {
    /// Publish the complete packet in FIFO order, or return false without writing.
    #[must_use]
    pub fn try_write(&mut self, _packet: &[S::Frame]) -> bool {
        false
    }
}

impl<I: SequenceCell, S: FrameSlot> Endpoint<'_, I, S, ConsumerCursor> {
    /// Copy the oldest `out.len()` frames and retire them. On shortage leave
    /// `out` and both cursors unchanged.
    #[must_use]
    pub fn try_read(&mut self, _out: &mut [S::Frame]) -> bool {
        false
    }
}

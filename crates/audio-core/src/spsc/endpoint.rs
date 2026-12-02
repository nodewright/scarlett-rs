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
    pub fn try_write(&mut self, packet: &[S::Frame]) -> bool {
        let Ok(count) = u32::try_from(packet.len()) else {
            return false;
        };
        let Some(plan) = self
            .cursor
            .plan_write(self.head.acquire(), self.capacity, count)
        else {
            return false;
        };
        for (index, frame) in plan.first.chain(plan.second).zip(packet) {
            self.slots[index as usize].write(*frame);
        }
        self.cursor = plan.next;
        self.tail.release(plan.next.sequence);
        true
    }
}

impl<I: SequenceCell, S: FrameSlot> Endpoint<'_, I, S, ConsumerCursor> {
    /// Copy the oldest `out.len()` frames and retire them. On shortage leave
    /// `out` and both cursors unchanged.
    #[must_use]
    pub fn try_read(&mut self, out: &mut [S::Frame]) -> bool {
        let Some(staged) = self.stage_read(out) else {
            return false;
        };
        staged.retire();
        true
    }

    /// Copy the prefix, keeping the shared head and local cursor unchanged.
    /// Dropping the receipt lets the sole reader retry this same prefix.
    pub(crate) fn stage_read(&mut self, out: &mut [S::Frame]) -> Option<StagedRead<'_, I>> {
        let count = u32::try_from(out.len()).ok()?;
        let plan = self
            .cursor
            .plan_read(self.tail.acquire(), self.capacity, count)?;
        for (index, frame) in plan.first.chain(plan.second).zip(out) {
            *frame = self.slots[index as usize].read();
        }
        Some(StagedRead {
            head: self.head,
            cursor: &mut self.cursor,
            next: plan.next,
        })
    }
}

/// Exclusive authority to retire the prefix just staged by this reader.
pub(crate) struct StagedRead<'a, I> {
    head: &'a I,
    cursor: &'a mut ConsumerCursor,
    next: ConsumerCursor,
}

impl<I: SequenceCell> StagedRead<'_, I> {
    pub(crate) fn retire(self) {
        *self.cursor = self.next;
        self.head.release(self.next.sequence);
    }
}

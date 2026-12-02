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
        let Ok(count) = u32::try_from(out.len()) else {
            return false;
        };
        let Some(plan) = self
            .cursor
            .plan_read(self.tail.acquire(), self.capacity, count)
        else {
            return false;
        };
        for (index, frame) in plan.first.chain(plan.second).zip(out) {
            *frame = self.slots[index as usize].read();
        }
        self.cursor = plan.next;
        self.head.release(plan.next.sequence);
        true
    }
}

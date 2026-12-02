use crate::{
    packet_range,
    ring::ProducerCursor,
    spsc::{Endpoint, FrameSlot, SequenceCell},
};

/// One submitted packet slot and its matching completion.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct CapturePacket {
    /// Submitted byte offset in the transfer buffer.
    pub offset: usize,
    /// Requested byte count for this slot.
    pub requested_length: u32,
    /// Bytes actually received for this packet.
    pub actual_length: u32,
    /// Per-packet completion status; zero means success.
    pub status: i32,
}

impl CapturePacket {
    /// Publish this completed Solo packet as whole eight-byte frames. Return
    /// the accepted byte count (including zero), or `None` without writing if
    /// the descriptor is invalid or the producer cannot admit the whole packet.
    ///
    /// The caller must match the completion to its submitted slot, decide it
    /// is still deliverable, and own the transfer buffer after DMA retirement.
    /// Call in descriptor order; a refusal does not consume any FIFO space.
    #[must_use]
    pub fn publish_solo<I: SequenceCell, S: FrameSlot<Frame = [u8; 8]>>(
        self,
        transfer: &[u8],
        endpoint_max: u16,
        producer: &mut Endpoint<'_, I, S, ProducerCursor>,
    ) -> Option<usize> {
        let slot_end = self.completed_slot_end(transfer.len(), endpoint_max)?;
        let payload =
            &transfer[packet_range(self.offset, self.actual_length, 8, endpoint_max, slot_end)?];
        let (frames, _) = payload.as_chunks::<8>();
        producer.try_write(frames).then_some(payload.len())
    }

    pub(super) fn completed_slot_end(
        self,
        transfer_bytes: usize,
        endpoint_max: u16,
    ) -> Option<usize> {
        if self.status != 0 {
            return None;
        }
        // Only the actual payload must contain whole frames. A reserved slot
        // may be longer than a short completion, but cannot extend outside DMA.
        packet_range(
            self.offset,
            self.requested_length,
            1,
            endpoint_max,
            transfer_bytes,
        )
        .map(|slot| slot.end)
    }
}

use crate::{
    packing::UrbPacking,
    ring::ProducerCursor,
    spsc::{Endpoint, FrameSlot, SequenceCell},
};

use super::{CapturePacket, CaptureResult};
use core::ops::Range;

/// Fields returned by the backend for one submitted packet, in descriptor order.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct CaptureCompletion {
    /// Number of bytes received in the reservation.
    pub actual_length: u32,
    /// Per-packet status; zero denotes success.
    pub status: i32,
}

/// Submitted fixed-stride reservations for a single packed Solo capture URB.
pub struct SoloCaptureLayout {
    packing: UrbPacking,
    slot_bytes: u16,
}

impl SoloCaptureLayout {
    /// Validate the requested slot size and backing capacity before submission.
    #[must_use]
    pub fn prepare(
        packing: UrbPacking,
        slot_bytes: u32,
        endpoint_max: u16,
        capacity: usize,
    ) -> Option<Self> {
        let slot_bytes = u16::try_from(slot_bytes).ok()?;
        let length = usize::from(slot_bytes).checked_mul(usize::from(packing.microframes()))?;
        (slot_bytes != 0 && slot_bytes <= endpoint_max && length <= capacity).then_some(Self {
            packing,
            slot_bytes,
        })
    }

    /// Length to submit, excluding unused space in the backing buffer.
    #[must_use]
    pub fn transfer_bytes(&self) -> usize {
        usize::from(self.slot_bytes) * usize::from(self.packing.microframes())
    }

    /// Exact byte reservations to put in the backend's descriptors, in order.
    pub fn slots(&self) -> impl ExactSizeIterator<Item = Range<usize>> {
        let width = usize::from(self.slot_bytes);
        (0..usize::from(self.packing.microframes())).map(move |i| i * width..(i + 1) * width)
    }

    /// Publish from the original slots. Return `None` before writing if the
    /// descriptor count or backing slice cannot represent the submitted URB.
    /// Otherwise count per-packet drops and continue in descriptor order.
    ///
    /// The caller must match this layout, buffer and ordered replies to the
    /// same submitted request and gate delivery after DMA ownership ends.
    #[must_use]
    pub fn publish<I: SequenceCell, S: FrameSlot<Frame = [u8; 8]>>(
        &self,
        completions: &[CaptureCompletion],
        transfer: &[u8],
        producer: &mut Endpoint<'_, I, S, ProducerCursor>,
    ) -> Option<CaptureResult> {
        let slots = self.slots();
        if slots.len() != completions.len() || transfer.len() < self.transfer_bytes() {
            return None;
        }
        let mut result = CaptureResult::default();
        for (slot, completion) in slots.zip(completions) {
            let packet = CapturePacket {
                offset: slot.start,
                requested_length: u32::from(self.slot_bytes),
                actual_length: completion.actual_length,
                status: completion.status,
            };
            if let Some(bytes) = packet.publish_solo(transfer, self.slot_bytes, producer) {
                result.copied_bytes += bytes;
            } else {
                result.dropped_packets += 1;
            }
        }
        Some(result)
    }
}

#[cfg(kani)]
mod proofs;

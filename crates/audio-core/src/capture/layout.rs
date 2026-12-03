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
mod proofs {
    use super::*;
    use crate::spsc::FrameEnds;
    use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

    #[kani::proof]
    #[kani::unwind(6)]
    fn packed_slots_cover_exactly_the_submitted_prefix() {
        let packing: UrbPacking = kani::any();
        let width: u32 = kani::any();
        let limit: u16 = kani::any();
        let capacity: usize = kani::any();
        let expected = u64::from(width) * u64::from(packing.microframes());
        let layout = SoloCaptureLayout::prepare(packing, width, limit, capacity);
        kani::assert(
            layout.is_some()
                == (width != 0 && width <= u32::from(limit) && expected <= capacity as u64),
            "admit exactly the nonempty slots that all fit the endpoint and backing storage",
        );
        if let Some(layout) = layout {
            let mut next = 0;
            for slot in layout.slots() {
                assert_eq!(slot.start, next);
                assert_eq!(slot.len() as u64, u64::from(width));
                next = slot.end;
            }
            assert_eq!(next as u64, expected);
            assert_eq!(layout.transfer_bytes(), next);
            kani::cover!(
                width == u32::from(u16::MAX) && packing == UrbPacking::Four && next == capacity
            );
        }
        kani::cover!(width == 65_544 && limit == 200 && expected <= capacity as u64);
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn packed_giveback_preserves_the_order_of_admitted_slots() {
        let packing: UrbPacking = kani::any();
        let count = usize::from(packing.microframes());
        let layout = SoloCaptureLayout::prepare(packing, 8, 8, 32).unwrap();
        let replies: [CaptureCompletion; 4] = kani::any();
        let n: usize = kani::any();
        let len: usize = kani::any();
        kani::assume(n <= replies.len() && len <= 32);
        let data: [u8; 32] = kani::any();
        let (mut h, mut t) = (AtomicU32::new(0), AtomicU32::new(0));
        let mut cells = [const { AtomicU64::new(u64::MAX) }; 2];
        let mut ends = FrameEnds::start(&mut h, &mut t, &mut cells, 0).unwrap();
        let actual = layout.publish(&replies[..n], &data[..len], &mut ends.producer);

        let mut frames = 0;
        let mut drops = 0;
        let mut expected = [u64::MAX; 2];
        if n == count && len >= count * 8 {
            for (i, reply) in replies[..count].iter().enumerate() {
                match (reply.status, reply.actual_length) {
                    (0, 0) => {}
                    (0, 8) if frames < expected.len() => {
                        expected[frames] =
                            u64::from_le_bytes(data[i * 8..i * 8 + 8].try_into().unwrap());
                        frames += 1;
                    }
                    _ => drops += 1,
                }
            }
            assert_eq!(
                actual,
                Some(CaptureResult {
                    copied_bytes: frames * 8,
                    dropped_packets: drops
                })
            );
            kani::cover!(frames == 2 && drops == 2 && replies[0].status != 0);
            kani::cover!(count == 4 && frames == 2 && drops == 0 && replies[3].actual_length == 0);
        } else {
            assert!(actual.is_none());
            kani::cover!(n == count && len == count * 8 - 1);
            kani::cover!(n != count && len == 32);
        }
        assert_eq!(t.load(Ordering::Relaxed) as usize, frames);
        assert_eq!(h.load(Ordering::Relaxed), 0);
        let index: usize = kani::any();
        kani::assume(index < cells.len());
        kani::assert(
            cells[index].load(Ordering::Relaxed) == expected[index],
            "only admitted slots reach the FIFO, in submission order",
        );
    }
}

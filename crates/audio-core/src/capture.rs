//! Host-side handling of an isochronous capture completion.

use crate::capture_packet_range;
use core::ops::Range;

mod grant;
mod layout;
mod packet;

pub use layout::{CaptureCompletion, SoloCaptureLayout};
pub use packet::CapturePacket;

impl CapturePacket {
    fn received_range(
        self,
        transfer_bytes: usize,
        frame_bytes: u32,
        endpoint_max: u16,
        writable_bytes: usize,
    ) -> Option<Range<usize>> {
        let slot_end = self.completed_slot_end(transfer_bytes, endpoint_max)?;
        capture_packet_range(
            self.offset,
            self.actual_length,
            frame_bytes,
            endpoint_max,
            slot_end,
            writable_bytes,
        )
    }
}

/// Result for one batch; counts are local to this call.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CaptureResult {
    /// Number of bytes filled in FIFO order across the writable grant.
    pub copied_bytes: usize,
    /// Number of packets rejected without copying any of their bytes.
    pub dropped_packets: usize,
}

/// Copy whole received packets in descriptor order into the two spans of one
/// producer-owned byte grant. Count a rejected packet and continue.
///
/// The caller decides whether the completed URB may deliver data, matches its
/// packets to their submitted slots, and supplies a stable buffer after device
/// ownership ends. The spans are in FIFO order and are exclusively writable
/// for this call. Only the `copied_bytes` prefix may subsequently be published.
/// A successful zero-byte packet with valid geometry is not a drop.
#[must_use]
pub fn copy_capture_packets(
    packets: &[CapturePacket],
    transfer: &[u8],
    frame_bytes: u32,
    endpoint_max: u16,
    grant: (&mut [u8], &mut [u8]),
) -> CaptureResult {
    let (mut first, mut second) = grant;
    let mut result = CaptureResult::default();
    for packet in packets {
        let writable = first.len() + second.len();
        let Some(range) =
            packet.received_range(transfer.len(), frame_bytes, endpoint_max, writable)
        else {
            result.dropped_packets += 1;
            continue;
        };
        let payload = &transfer[range];
        (first, second) = grant::copy_payload(payload, first, second);
        result.copied_bytes += payload.len();
    }
    result
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::spsc::FrameEnds;
    use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

    // Mathematical end of the submitted reservation; compare the two lengths
    // directly so an overlong reply cannot borrow the next packet's bytes.
    fn admissible(
        packet: CapturePacket,
        capacity: usize,
        stride: u32,
        limit: u16,
        writable: usize,
    ) -> bool {
        packet.status == 0
            && packet.requested_length <= u32::from(limit)
            && packet.offset as u128 + u128::from(packet.requested_length) <= capacity as u128
            && packet.actual_length <= packet.requested_length
            && stride != 0
            && packet.actual_length.is_multiple_of(stride)
            && u128::from(packet.actual_length) <= writable as u128
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn shared_capture_publishes_exactly_the_admitted_packet() {
        const CAP: usize = 3;
        let sequence: u32 = kani::any();
        let (mut head, mut tail) = (AtomicU32::new(0), AtomicU32::new(0));
        let before: u64 = kani::any();
        let mut slots = core::array::from_fn::<_, CAP, _>(|_| AtomicU64::new(before));
        let mut ends = FrameEnds::start(&mut head, &mut tail, &mut slots, sequence).unwrap();
        let advance: usize = kani::any();
        let used: usize = kani::any();
        kani::assume(advance < CAP && used <= CAP);
        let old = [before.to_le_bytes(); CAP];
        assert!(ends.producer.try_write(&old[..advance]));
        assert!(ends.consumer.try_read(&mut [[0; 8]; CAP][..advance]));
        assert!(ends.producer.try_write(&old[..used]));

        let transfer: [u8; 25] = kani::any();
        let packet: CapturePacket = kani::any();
        let limit: u16 = kani::any();
        let admit = admissible(packet, transfer.len(), 8, limit, (CAP - used) * 8);
        let accepted = packet.publish_solo(&transfer, limit, &mut ends.producer);
        kani::assert(
            accepted == admit.then_some(packet.actual_length as usize),
            "publish only successful whole packets within their own reservation and available frames",
        );
        let count = if admit {
            packet.actual_length as usize / 8
        } else {
            0
        };
        let first = (advance + used) % CAP;
        let index: usize = kani::any();
        let byte: usize = kani::any();
        kani::assume(index < CAP && byte < 8);
        let distance = (index + CAP - first) % CAP;
        let expected = if distance < count {
            transfer[packet.offset + 8 * distance + byte]
        } else {
            before.to_le_bytes()[byte]
        };
        kani::assert(
            slots[index].load(Ordering::Relaxed).to_le_bytes()[byte] == expected,
            "only the newly published frames contain the actual payload in FIFO order",
        );
        let start = sequence.wrapping_add((advance + used) as u32);
        assert_eq!(
            head.load(Ordering::Relaxed),
            sequence.wrapping_add(advance as u32)
        );
        assert_eq!(
            tail.load(Ordering::Relaxed),
            start.wrapping_add(count as u32)
        );
        kani::cover!(first + count > CAP && start.wrapping_add(count as u32) < start);
        kani::cover!(used == CAP && accepted == Some(0));
        kani::cover!(admissible(packet, transfer.len(), 8, limit, usize::MAX) && !admit);
    }

    #[kani::proof]
    fn completion_range_is_confined_to_its_submitted_slot() {
        let packet: CapturePacket = kani::any();
        let capacity: usize = kani::any();
        let stride: u32 = kani::any();
        let limit: u16 = kani::any();
        let writable: usize = kani::any();
        let range = packet.received_range(capacity, stride, limit, writable);
        kani::assert(
            range.is_some() == admissible(packet, capacity, stride, limit, writable),
            "admit exactly successful whole packets inside their reservation and grant",
        );
        if let Some(range) = range {
            kani::assert(
                range.start == packet.offset
                    && range.end as u128
                        == packet.offset as u128 + u128::from(packet.actual_length),
                "return exactly the received bytes",
            );
            kani::cover!(
                packet.actual_length < packet.requested_length
                    && range.len() == writable
                    && writable > 0
            );
            kani::cover!(range.is_empty() && range.end == capacity && writable == 0);
        }
    }

    #[kani::proof]
    #[kani::unwind(8)]
    fn batch_preserves_packet_order_and_every_unwritten_byte() {
        let packets: [CapturePacket; 2] = kani::any();
        let dma: [u8; 6] = kani::any();
        let before: [u8; 4] = kani::any();
        let mut out = before;
        let split: usize = kani::any();
        let first_len: usize = kani::any();
        let second_len: usize = kani::any();
        kani::assume(split <= out.len());
        kani::assume(first_len <= out.len() - split && second_len <= split);
        let stride: u32 = kani::any();
        let limit: u16 = kani::any();
        let (low, high) = out.split_at_mut(split);
        let result = copy_capture_packets(
            &packets,
            &dma,
            stride,
            limit,
            (&mut high[..first_len], &mut low[..second_len]),
        );

        // Track one arbitrary physical byte through the logical FIFO. Bytes
        // outside both spans, or after the last accepted payload, stay intact.
        let k: usize = kani::any();
        kani::assume(k < out.len());
        let logical = if (split..split + first_len).contains(&k) {
            Some(k - split)
        } else if k < second_len {
            Some(first_len + k)
        } else {
            None
        };
        let mut expected = before[k];
        let mut copied = 0;
        let mut dropped = 0;
        for packet in packets {
            if admissible(
                packet,
                dma.len(),
                stride,
                limit,
                first_len + second_len - copied,
            ) {
                let next = copied + packet.actual_length as usize;
                if let Some(i) = logical
                    && (copied..next).contains(&i)
                {
                    expected = dma[packet.offset + (i - copied)];
                }
                copied = next;
            } else {
                dropped += 1;
            }
        }
        kani::assert(
            result.copied_bytes == copied && result.dropped_packets == dropped,
            "report exactly the delivered bytes and the rejected packet count",
        );
        kani::assert(
            out[k] == expected,
            "only accepted bytes fill the FIFO prefix in descriptor order",
        );
        kani::cover!(dropped == 1 && packets[0].status != 0 && copied > first_len && first_len > 0);
        kani::cover!(
            dropped == 0
                && packets[0].actual_length > 0
                && packets[1].actual_length > 0
                && copied > first_len
                && first_len > 0
        );
        kani::cover!(dropped == 2 && copied == 0);
    }
}

//! Host-side preparation of one Solo playback packet.

use crate::solo_playback_packet_bytes;
use core::ops::Range;

/// Fill one reserved transfer slot from the two readable spans of a FIFO grant.
///
/// The caller owns `transfer` before DMA submission and supplies the slot's
/// half-open byte range and a stable grant in read order. On success, the
/// returned count is both the packet length to submit and the number of grant
/// bytes used. The remainder of the slot is untouched. An invalid proposal,
/// reservation or insufficient grant returns `None` without writing any bytes.
/// This function does not submit a packet or advance the ring's consumer.
#[must_use]
pub fn fill_solo_playback_packet(
    rate_hz: u32,
    frames: u32,
    endpoint_max: u16,
    grant: (&[u8], &[u8]),
    transfer: &mut [u8],
    slot: Range<usize>,
) -> Option<usize> {
    let bytes = usize::try_from(solo_playback_packet_bytes(rate_hz, frames, endpoint_max)?).ok()?;
    let packet = transfer.get_mut(slot)?.get_mut(..bytes)?;
    let (leading, wrapped) = grant;
    let first = &leading[..leading.len().min(bytes)];
    let second = wrapped.get(..bytes - first.len())?;
    let (head, tail) = packet.split_at_mut(first.len());
    head.copy_from_slice(first);
    tail.copy_from_slice(second);
    Some(bytes)
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn playback_copy_changes_exactly_the_admitted_fifo_prefix() {
        let ring: [u8; 52] = kani::any();
        let split: usize = kani::any();
        let end: usize = kani::any();
        let wrap_len: usize = kani::any();
        kani::assume(wrap_len <= split && split <= end && end <= ring.len());
        let grant = (&ring[split..end], &ring[..wrap_len]);
        let before: [u8; 54] = kani::any();
        let mut transfer = before;
        let start: usize = kani::any();
        let stop: usize = kani::any();
        let rate: u32 = kani::any();
        let frames: u32 = kani::any();
        let limit: u16 = kani::any();
        let result =
            fill_solo_playback_packet(rate, frames, limit, grant, &mut transfer, start..stop);
        // Packet-size admissibility is proved separately for all inputs. Here
        // compare the copy with mathematical extents and logical FIFO indices.
        let first = end - split;
        let expected = solo_playback_packet_bytes(rate, frames, limit)
            .map(|bytes| bytes as usize)
            .filter(|&bytes| {
                stop <= transfer.len()
                    && start as u128 + bytes as u128 <= stop as u128
                    && bytes <= first + wrap_len
            });
        kani::assert(
            result == expected,
            "admit the complete packet, reservation and readable grant",
        );
        let i: usize = kani::any();
        kani::assume(i < transfer.len());
        let mut value = before[i];
        if let Some(bytes) = expected
            && i >= start
            && i - start < bytes
        {
            let logical = i - start;
            value = if logical < first {
                ring[split + logical]
            } else {
                ring[logical - first]
            };
        }
        kani::assert(
            transfer[i] == value,
            "exact FIFO byte or original transfer byte",
        );
        kani::cover!(result == Some(48) && start != 0 && first > 0 && first < 48);
        kani::cover!(result == Some(40) && first == 0 && start + 40 == stop);
        kani::cover!(
            rate == 44_100
                && frames == 6
                && limit == 48
                && stop == 54
                && start == 0
                && first + wrap_len == 47
                && result.is_none()
        );
    }
}

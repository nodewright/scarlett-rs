//! Host-side preparation of one Solo playback packet.

use core::ops::Range;

/// Fill one reserved transfer slot from the two readable spans of a FIFO grant.
#[must_use]
pub fn fill_solo_playback_packet(
    _rate_hz: u32,
    _frames: u32,
    _endpoint_max: u16,
    _grant: (&[u8], &[u8]),
    _transfer: &mut [u8],
    _slot: Range<usize>,
) -> Option<usize> {
    None
}

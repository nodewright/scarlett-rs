/// Return the byte length of a proposed playback packet for one 125 µs Solo
/// service interval, or `None` when the rate, frame count or byte limit rules it out.
#[must_use]
pub fn solo_playback_packet_bytes(_rate_hz: u32, _frames: u32, _endpoint_max: u16) -> Option<u32> {
    None
}

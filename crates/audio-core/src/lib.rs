#![no_std]
#![forbid(unsafe_code)]
//! Allocation-free validation of Scarlett Solo USB endpoint and packet geometry.

use core::ops::Range;

pub mod capture;
pub mod clock_exchange;
pub mod clock_source;
mod configuration;
pub mod control_dispatch;
pub use configuration::{
    ConfigurationError, SoloProbeConfiguration, SoloStreamClock, solo_configuration_clock,
    solo_probe_configuration, solo_vendor_interface, validate_solo_streaming_endpoints,
};
pub mod direct_monitor;
pub mod easy_start;
pub mod input_peaks;
pub mod lifecycle;
pub mod packing;
pub mod pcm_position;
pub mod playback;
pub mod playback_completion;
pub mod playback_submission;
pub mod probe_claims;
pub mod probe_startup;
pub mod requests;
pub mod ring;
pub mod rx_jitter;
pub mod solo_control;
mod solo_rate;
pub mod spsc;
pub mod switch_change;
pub mod switch_read;
pub mod telemetry_sequence;
pub use solo_rate::{SoloPlaybackClock, solo_nominal_q16_16, solo_playback_packet_bytes};
pub mod vendor_exchange;
pub mod xruns;

#[cfg(kani)]
mod proofs;

/// Streaming direction of a recognized Solo endpoint.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum SoloEndpoint {
    /// Isochronous OUT endpoint.
    Playback,
    /// Isochronous IN endpoint.
    Capture,
}

/// Match the Solo Gen 3 using host-endian USB IDs and the negotiated link
/// classification (`USB_SPEED_HIGH` exactly). Check the streaming configuration
/// separately with [`validate_solo_streaming_endpoints`].
#[must_use]
pub const fn matches_solo_device(vendor_id: u16, product_id: u16, is_high_speed: bool) -> bool {
    is_high_speed && vendor_id == 0x1235 && product_id == 0x8211
}

/// Recognize a standard endpoint prefix at a known descriptor boundary in
/// the observed Solo high-speed altsetting. Additional descriptors may follow.
#[must_use]
pub fn parse_solo_endpoint(descriptor: &[u8]) -> Option<SoloEndpoint> {
    // bLength, ENDPOINT, address, synchronous isochronous data,
    // wMaxPacketSize (little endian), bInterval.
    let [7, 5, address, 0x0d, 200, 0, 1, ..] = descriptor else {
        return None;
    };
    match address {
        0x01 => Some(SoloEndpoint::Playback),
        0x81 => Some(SoloEndpoint::Capture),
        _ => None,
    }
}

/// Validate a single packet before slicing a DMA buffer of `dma_capacity`
/// bytes. This checks byte geometry, not ring space or ownership of the buffer.
#[must_use]
pub fn packet_range(
    offset: usize,
    actual_length: u32,
    frame_bytes: u32,
    endpoint_max: u16,
    dma_capacity: usize,
) -> Option<Range<usize>> {
    if actual_length > u32::from(endpoint_max)
        || frame_bytes == 0
        || !actual_length.is_multiple_of(frame_bytes)
    {
        return None;
    }
    let length = usize::try_from(actual_length).ok()?;
    let end = offset.checked_add(length)?;
    (end <= dma_capacity).then_some(offset..end)
}

/// Return the captured packet's DMA byte range if it fits the writable ring
/// grant. `writable_ring_bytes` is space the producer owns for this transfer;
/// the ring's total capacity or a stale free-space reading is not a grant.
#[must_use]
pub fn capture_packet_range(
    offset: usize,
    actual_length: u32,
    frame_bytes: u32,
    endpoint_max: u16,
    dma_capacity: usize,
    writable_ring_bytes: usize,
) -> Option<Range<usize>> {
    packet_range(
        offset,
        actual_length,
        frame_bytes,
        endpoint_max,
        dma_capacity,
    )
    .filter(|packet| packet.len() <= writable_ring_bytes)
}

use super::{SoloEndpoint, SoloStreamClock, solo_configuration_clock, solo_vendor_interface};

/// Descriptor targets for a Solo probe, before interface claims or USB I/O.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SoloProbeConfiguration {
    /// Clock linked to the playback terminal.
    pub playback_clock: SoloStreamClock,
    /// Clock linked to the capture terminal, possibly different from playback.
    pub capture_clock: SoloStreamClock,
    /// Vendor interface whose default altsetting owns the notification endpoint.
    pub vendor_interface: u8,
}

/// Resolve the descriptor targets for one high-speed Solo's `AudioControl`
/// probe. Supply host-endian IDs, the callback's (interface number, alternate
/// setting), and the complete current configuration from the same attachment.
/// A result describes available settings; it does not select an alternate,
/// start polling, establish a rate or advertise a capability.
#[must_use]
pub fn solo_probe_configuration(
    _usb_ids: (u16, u16),
    _high_speed: bool,
    _callback: (u8, u8),
    configuration: &[u8],
) -> Option<SoloProbeConfiguration> {
    Some(SoloProbeConfiguration {
        playback_clock: solo_configuration_clock(configuration, SoloEndpoint::Playback)?,
        capture_clock: solo_configuration_clock(configuration, SoloEndpoint::Capture)?,
        vendor_interface: solo_vendor_interface(configuration)?,
    })
}

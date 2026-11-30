use super::SoloEndpoint;

/// Descriptor target for clock reads on one Scarlett Solo attachment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SoloStreamClock {
    /// Number of the owning AudioControl interface.
    pub control_interface: u8,
    /// Linked frequency-readable clock source entity.
    pub source_id: u8,
    /// `bmControls` from that same clock source descriptor.
    pub source_controls: u8,
}

/// Resolve the selected direction's clock in one complete Solo configuration.
#[must_use]
pub fn solo_configuration_clock(
    _configuration: &[u8],
    _direction: SoloEndpoint,
) -> Option<SoloStreamClock> {
    None
}

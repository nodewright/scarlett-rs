//! Descriptor-side clock discovery for the observed Solo UAC2 topology.

use crate::SoloEndpoint;

/// Resolve an AudioStreaming terminal link in its function's complete UAC2
/// class-specific AudioControl block (header and entities only).
#[must_use]
pub fn resolve_solo_clock_source(
    _audio_control: &[u8],
    _direction: SoloEndpoint,
    _terminal_link: u8,
) -> Option<u8> {
    None
}

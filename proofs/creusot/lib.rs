//! Verify the production control and packet modules with the same shared rate predicate.

#[path = "../../crates/audio-core/src/capture/grant.rs"]
pub mod capture_grant;
#[path = "../../crates/audio-core/src/pcm_position.rs"]
pub mod pcm_position;
#[path = "../../crates/audio-core/src/playback.rs"]
pub mod playback;
#[path = "../../crates/audio-core/src/solo_control.rs"]
pub mod solo_control;
#[path = "../../crates/audio-core/src/solo_rate.rs"]
pub mod solo_rate;
#[cfg(creusot)]
use creusot_std::prelude::*;
use solo_rate::solo_playback_packet_bytes;

/// Check the exact-fill case as a caller of the internal production helper:
/// neither half of a wrapping grant has any writable bytes left afterwards.
#[cfg_attr(creusot, requires(payload@.len() == first@.len() + second@.len()))]
#[cfg_attr(creusot, ensures(result == (0usize, 0usize)))]
pub fn exact_capture_fill(payload: &[u8], first: &mut [u8], second: &mut [u8]) -> (usize, usize) {
    let (first, second) = capture_grant::copy_payload(payload, first, second);
    (first.len(), second.len())
}

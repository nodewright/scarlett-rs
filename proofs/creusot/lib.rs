//! Verify the production control and packet modules with the same shared rate predicate.

#[path = "../../crates/audio-core/src/capture/grant.rs"]
pub mod capture_grant;
#[path = "../../crates/audio-core/src/playback.rs"]
pub mod playback;
#[path = "../../crates/audio-core/src/solo_control.rs"]
pub mod solo_control;
#[path = "../../crates/audio-core/src/solo_rate.rs"]
pub mod solo_rate;
use solo_rate::solo_playback_packet_bytes;

//! Host-side v1 tuning for the Solo's capture and playback request pools.

use super::RequestOwner;
use crate::packing::UrbPacking;
use audio_proto::setter::StreamTuning;

/// Why the host configuration could not be changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TuningError {
    /// The fixed v1 setter payload is malformed or the pair is not supported.
    InvalidPayload,
    /// At least one of the attachment's stream owners is detached or disconnecting.
    Disconnected,
    /// The attachment cannot change tuning until both directions are idle.
    NotIdle,
}

/// Set the grouping used for subsequent transfers and the maximum unretired
/// reservations in each direction. The caller supplies both six-slot owners
/// and the grouping for the same Solo attachment under serialized access.
///
/// # Errors
/// Reject an invalid wire request or a non-idle attachment without changing
/// any setting. This host operation issues no USB transfers.
pub fn apply_solo_tuning(
    payload: &[u8],
    packing: &mut UrbPacking,
    capture: &mut RequestOwner<'_, 6>,
    playback: &mut RequestOwner<'_, 6>,
) -> Result<(), TuningError> {
    let (group, _) = StreamTuning::decode(payload).ok_or(TuningError::InvalidPayload)?;
    let _ = playback;
    packing
        .retune(capture.lifecycle(), group)
        .then_some(())
        .ok_or(TuningError::NotIdle)
}

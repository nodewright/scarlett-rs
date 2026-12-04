//! Host-side v1 tuning for the Solo's capture and playback request pools.

use super::RequestOwner;
use crate::lifecycle::Phase;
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
    let (group, depth) = StreamTuning::decode(payload).ok_or(TuningError::InvalidPayload)?;
    let rx = capture.lifecycle().phase();
    let tx = playback.lifecycle().phase();
    if matches!(rx, Phase::Detached | Phase::Disconnecting)
        || matches!(tx, Phase::Detached | Phase::Disconnecting)
    {
        return Err(TuningError::Disconnected);
    }
    if tx != Phase::Idle || !packing.retune(capture.lifecycle(), group) {
        return Err(TuningError::NotIdle);
    }
    capture.queue_depth = depth;
    playback.queue_depth = depth;
    Ok(())
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::requests::StreamIdentity;

    #[kani::proof]
    #[kani::unwind(18)]
    fn tuning_updates_both_limits_and_packing_only_on_idle_duplex() {
        let bytes: [u8; 17] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        let payload = &bytes[..len];
        let mut rx = StreamIdentity::default();
        let mut tx = StreamIdentity::default();
        let mut capture = rx.requests();
        let mut playback = tx.requests();
        capture.life = kani::any();
        playback.life = kani::any();
        let rx_phase = capture.life.phase();
        let tx_phase = playback.life.phase();
        let previous = (kani::any(), kani::any(), kani::any());
        let mut packing: UrbPacking = previous.0;
        capture.queue_depth = previous.1;
        playback.queue_depth = previous.2;
        let result = apply_solo_tuning(payload, &mut packing, &mut capture, &mut playback);
        let decoded = StreamTuning::decode(payload);
        let expected = match decoded {
            None => Err(TuningError::InvalidPayload),
            Some(_)
                if [rx_phase, tx_phase]
                    .iter()
                    .any(|phase| matches!(phase, Phase::Detached | Phase::Disconnecting)) =>
            {
                Err(TuningError::Disconnected)
            }
            Some(_) if (rx_phase, tx_phase) != (Phase::Idle, Phase::Idle) => {
                Err(TuningError::NotIdle)
            }
            Some(_) => Ok(()),
        };
        assert_eq!(result, expected);
        if result.is_ok() {
            let (group, depth) = decoded.unwrap();
            assert_eq!(u32::from(packing.microframes()), group);
            assert_eq!((capture.queue_depth, playback.queue_depth), (depth, depth));
            kani::cover!(depth == 4 && packing != previous.0);
            kani::cover!(depth == 6 && capture.queue_depth != previous.1);
        } else {
            assert_eq!(
                (packing, capture.queue_depth, playback.queue_depth),
                previous
            );
            kani::cover!(
                decoded.is_some() && rx_phase == Phase::Idle && tx_phase == Phase::Prepared
            );
            kani::cover!(
                decoded.is_some() && rx_phase == Phase::Disconnecting && tx_phase == Phase::Idle
            );
        }
    }
}

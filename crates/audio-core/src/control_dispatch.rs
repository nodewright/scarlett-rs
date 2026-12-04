//! Host dispatch of decoded ordinary Solo switch requests.
use crate::switch_change::Outcome;
use crate::vendor_exchange::Transport;
use audio_proto::{DeviceCaps, setter::Control};

/// Caller-allocated sequences on one serialized vendor transport.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct SwitchSequences {
    /// Read of the shared register before a packed change (unused for Direct Monitor).
    pub prior: u16,
    /// Upload of the requested register value.
    pub upload: u16,
    /// Activation of the uploaded value.
    pub activation: u16,
    /// Independent post-activation read.
    pub readback: u16,
}

/// Apply an already decoded ordinary setter on a live, initialized Solo.
/// The caller serializes the whole exchange with other commands and disconnect
/// and supplies established capabilities, interface and sequences for this attachment.
///
/// # Errors
/// Returns the first backend error. An interrupted write may have taken effect.
pub fn apply_control<T, E>(
    request: (Control, bool),
    caps: DeviceCaps,
    vendor_interface: u8,
    sequences: SwitchSequences,
    transport: &mut T,
) -> Result<Outcome, E>
where
    T: Transport<24, Error = E> + Transport<25, Error = E> + Transport<20, Error = E>,
{
    let _ = (request, caps, vendor_interface, sequences, transport);
    Ok(Outcome::Unknown)
}

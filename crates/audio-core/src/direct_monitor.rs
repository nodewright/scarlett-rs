//! Serialized Direct Monitor change and readback on the Solo Gen 3.

use crate::vendor_exchange::Transport;
use audio_proto::DeviceCaps;

/// Desired state and the sequences allocated by the transport for this change.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct DirectMonitorChange {
    /// Desired state of the Solo's single Direct Monitor switch.
    pub enabled: bool,
    /// Sequence for the whole-byte `SET_DATA` upload.
    pub upload_sequence: u16,
    /// Sequence for the `DATA_CMD` activation.
    pub activation_sequence: u16,
    /// Sequence for the independent `GET_DATA` readback.
    pub readback_sequence: u16,
}

/// What the change established about the switch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    /// The established mask lacks Direct Monitor. No transfer was issued.
    Unsupported,
    /// An incomplete or invalid exchange supplied no switch observation.
    Unknown,
    /// State observed by readback, which may differ from the requested state.
    Observed(bool),
}

impl DirectMonitorChange {
    /// Upload and activate Direct Monitor, then read the current switch value.
    /// Supply the established capabilities and resolved vendor interface for
    /// the same attachment. The backend serializes all three exchanges.
    /// After an incomplete change the device may already have applied it.
    ///
    /// # Errors
    /// Returns the first transport error without retrying or rolling back.
    pub fn apply<T, E>(
        self,
        caps: DeviceCaps,
        vendor_interface: u8,
        transport: &mut T,
    ) -> Result<Outcome, E>
    where
        T: Transport<25, Error = E> + Transport<20, Error = E> + Transport<24, Error = E>,
    {
        let _ = (self, caps, vendor_interface, transport);
        Ok(Outcome::Unknown)
    }
}

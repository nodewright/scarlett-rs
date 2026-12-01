//! Host policy for the Solo's persistent Easy Start (MSD) setting.

use audio_proto::DeviceCaps;

/// Studio profile whose selection may observe Easy Start.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Profile {
    /// Rocksmith 2014.
    Rocksmith2014,
    /// Guitar Rig or DAW.
    GuitarRigDaw,
    /// Voice or streaming.
    VoiceStreaming,
}

/// Reason for checking Easy Start on one attachment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Action {
    /// Discover device state at probe.
    Probe,
    /// Report device state during profile selection.
    SelectProfile(Profile),
    /// The user cancelled the separate setup action.
    CancelSetup,
    /// The user explicitly confirmed disabling Easy Start on this attachment.
    ConfirmDisable,
}

/// Outcome for Easy Start only; an observation is not a guarantee of persistence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    /// The user cancelled setup.
    Cancelled,
    /// The established capability mask does not advertise MSD control.
    Unsupported,
    /// Capabilities or current switch state could not be established.
    Unknown,
    /// The backend observed the current switch value.
    Observed {
        /// Whether Easy Start was enabled at the read.
        enabled: bool,
    },
}

/// Serialized operations bound to one attachment throughout a policy call.
pub trait Backend {
    /// Failure reported by the persistent disable operation.
    type Error;
    /// Established capabilities for this attachment, if known.
    fn capabilities(&self) -> Option<DeviceCaps>;
    /// Fresh, validated MSD readback; `None` if no observation was obtained.
    fn read_enabled(&mut self) -> Option<bool>;
    /// Request persistent disable. A successful transaction does not imply readback.
    ///
    /// # Errors
    /// Returns the backend's error on failure, including loss of the attachment.
    fn disable_persistently(&mut self) -> Result<(), Self::Error>;
}

/// Handle the MSD part of probe, profile selection or explicit setup.
///
/// # Errors
/// Returns the backend error if a requested disable failed.
pub fn handle<B: Backend>(_action: Action, _backend: &mut B) -> Result<Outcome, B::Error> {
    Ok(Outcome::Unknown)
}

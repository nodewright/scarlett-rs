//! Host policy for the Solo's persistent Easy Start (MSD) setting.

use audio_proto::{Capability, DeviceCaps};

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
    /// Live guitar through the Ch 2 amp path.
    LiveGuitar,
    /// Dry Ch 2 recording with an optional independent mic track.
    DiRecording,
    /// Voice recording and restoration of the previous reversible settings.
    VoiceRestore,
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
/// Only a confirmed setup on a supported device observed to be enabled can
/// request a disable. After a successful request, report a fresh observation.
/// The caller binds the confirmation and the backend to the same attachment.
///
/// # Errors
/// Returns the backend error if a requested disable failed.
pub fn handle<B: Backend>(action: Action, backend: &mut B) -> Result<Outcome, B::Error> {
    if action == Action::CancelSetup {
        return Ok(Outcome::Cancelled);
    }
    let Some(caps) = backend.capabilities() else {
        return Ok(Outcome::Unknown);
    };
    if !caps.supports(Capability::MsdModeLock) {
        return Ok(Outcome::Unsupported);
    }
    let mut observation = backend.read_enabled();
    if action == Action::ConfirmDisable && observation == Some(true) {
        backend.disable_persistently()?;
        observation = backend.read_enabled();
    }
    Ok(observation.map_or(Outcome::Unknown, |enabled| Outcome::Observed { enabled }))
}

#[cfg(kani)]
mod proofs {
    use super::{Action, Backend, DeviceCaps, Outcome, Profile, handle};
    use audio_proto::CAP_MSD_MODE_LOCK;

    struct Recorder {
        mask: Option<u64>,
        before: Option<bool>,
        after: Option<bool>,
        write: Result<(), u8>,
        reads: u8,
        wrote: bool,
    }

    impl Backend for Recorder {
        type Error = u8;

        fn capabilities(&self) -> Option<DeviceCaps> {
            self.mask.map(DeviceCaps)
        }

        fn read_enabled(&mut self) -> Option<bool> {
            self.reads += 1;
            if self.reads == 1 {
                self.before
            } else {
                kani::assert(
                    self.reads == 2 && self.wrote && self.write.is_ok(),
                    "readback occurs once and only after a successful disable",
                );
                self.after
            }
        }

        fn disable_persistently(&mut self) -> Result<(), u8> {
            kani::assert(
                self.reads == 1 && !self.wrote,
                "one write after the first read",
            );
            self.wrote = true;
            self.write
        }
    }

    #[kani::proof]
    fn persistent_disable_requires_confirmation_support_and_observed_on() {
        let action: Action = kani::any();
        let mut backend = Recorder {
            mask: kani::any(),
            before: kani::any(),
            after: kani::any(),
            write: kani::any(),
            reads: 0,
            wrote: false,
        };
        let result = handle(action, &mut backend);
        let supported = backend
            .mask
            .is_some_and(|mask| mask & CAP_MSD_MODE_LOCK != 0);
        let should_read = supported && action != Action::CancelSetup;
        let should_write =
            supported && action == Action::ConfirmDisable && backend.before == Some(true);
        let readback = should_write && backend.write.is_ok();
        kani::assert(
            backend.wrote == should_write,
            "exact authority for persistent disable",
        );
        kani::assert(
            backend.reads == u8::from(should_read) + u8::from(readback),
            "read only on a supported active request and after successful write",
        );
        let observed = if readback {
            backend.after
        } else {
            backend.before
        };
        let expected = match (action, backend.mask, supported, should_write, backend.write) {
            (Action::CancelSetup, ..) => Ok(Outcome::Cancelled),
            (_, None, ..) => Ok(Outcome::Unknown),
            (_, _, false, ..) => Ok(Outcome::Unsupported),
            (_, _, _, true, Err(error)) => Err(error),
            _ => Ok(observed.map_or(Outcome::Unknown, |enabled| Outcome::Observed { enabled })),
        };
        kani::assert(
            result == expected,
            "report observed state or the actual failure",
        );
        kani::cover!(
            action == Action::SelectProfile(Profile::Rocksmith2014)
                && backend.before == Some(true)
                && backend.reads == 1
                && !backend.wrote
        );
        let observed_enabled = backend.before == Some(true) && backend.reads == 1 && !backend.wrote;
        kani::cover!(action == Action::SelectProfile(Profile::LiveGuitar) && observed_enabled);
        kani::cover!(action == Action::SelectProfile(Profile::DiRecording) && observed_enabled);
        kani::cover!(action == Action::SelectProfile(Profile::VoiceRestore) && observed_enabled);
        kani::cover!(backend.wrote && result == Ok(Outcome::Unknown));
        kani::cover!(backend.wrote && result == Ok(Outcome::Observed { enabled: false }));
        kani::cover!(backend.wrote && result == Ok(Outcome::Observed { enabled: true }));
        kani::cover!(backend.wrote && result.is_err());
    }
}

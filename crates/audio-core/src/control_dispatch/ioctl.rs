//! Unified `/dev/scarlett0` Linux `ioctl` request validation and host dispatch.

use crate::SoloStreamClock;
use crate::clock_exchange::ClockReader;
use crate::packing::UrbPacking;
use crate::requests::RequestOwner;
use crate::telemetry_sequence::PublicationSequence;
use crate::vendor_exchange::Transport;
use audio_proto::{DeviceCaps, control_state::ControlState, device_info::DeviceInfo};

/// Rejection or transport error from unified `/dev/scarlett0` `ioctl` dispatch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IoctlError<E> {
    /// Unrecognized command number (`ENOTTY`).
    UnknownCommand,
    /// Invalid input length or malformed payload (`EINVAL`).
    InvalidInput,
    /// Mutating request issued on a read-only descriptor (`EACCES`).
    PermissionDenied,
    /// Attachment is absent, detached or disconnecting (`ENODEV`).
    Disconnected,
    /// Operation cannot proceed in the current lifecycle phase (`EBUSY`).
    Busy,
    /// Attachment is in a quiescent faulted state (`EIO`).
    Faulted,
    /// Device identity or requested control capability is unsupported (`EOPNOTSUPP`).
    Unsupported,
    /// Readback after write contradicted the requested switch state (`EREMOTEIO`).
    ReadbackMismatch,
    /// Incomplete, stale or noncanonical vendor protocol response (`EPROTO`).
    Protocol,
    /// Telemetry generation or reset epoch space is exhausted (`EOVERFLOW`).
    Overflow,
    /// Backend clock, vendor or telemetry publication failure.
    Transport(E),
}

impl<E> IoctlError<E> {
    /// Fixed negative Linux errno for host-side rejections, or `None` for [`Self::Transport`].
    #[must_use]
    pub const fn code_errno(&self) -> Option<i32> {
        let _ = self;
        None
    }

    /// Convert this error into a negative Linux errno, mapping backend errors via `map_transport`.
    #[must_use]
    pub fn into_negative_errno(self, map_transport: impl FnOnce(E) -> i32) -> i32 {
        let _ = (self, map_transport);
        -25
    }
}

/// Successful reply from unified `/dev/scarlett0` `ioctl` dispatch.
pub enum IoctlReply {
    /// Fixed 64-byte v1 `DeviceInfo` wire reply.
    Info(DeviceInfo),
    /// Fixed 32-byte v1 `ControlState` wire reply.
    Controls(ControlState),
    /// Ordinary control write confirmed by independent readback.
    ControlApplied,
    /// Idle stream packing and queue depth applied.
    TuningApplied,
    /// Telemetry reset snapshot published and accepted.
    TelemetryReset(PublicationSequence),
}

impl IoctlReply {
    /// Fixed wire bytes to copy back to userspace (`64` for `Info`, `32` for `Controls`, `0` otherwise).
    #[must_use]
    pub const fn output_bytes(&self) -> &[u8] {
        let _ = self;
        &[]
    }
}

/// Serialized USB, clock and telemetry publication backend for one live Solo attachment.
pub trait SoloIoctlBackend:
    ClockReader<Error = Self::IoError>
    + Transport<20, Error = Self::IoError>
    + Transport<24, Error = Self::IoError>
    + Transport<25, Error = Self::IoError>
{
    /// Backend transport or telemetry publication error.
    type IoError;

    /// Publish the planned reset epoch to the live telemetry page before acknowledgement.
    ///
    /// # Errors
    /// Returns the backend error if publication could not be completed.
    fn publish_telemetry_reset(&mut self, next: PublicationSequence) -> Result<(), Self::IoError>;
}

/// Serialized attachment state supplied to [`dispatch_ioctl`].
pub struct SoloIoctlAttachment<'a, 's, B> {
    /// Host-endian USB vendor and product IDs.
    pub usb_ids: (u16, u16),
    /// Whether the negotiated link speed is high speed (`480 Mbit/s`).
    pub high_speed: bool,
    /// Established device capabilities for this attachment.
    pub caps: DeviceCaps,
    /// Resolved vendor control interface number.
    pub vendor_interface: u8,
    /// Resolved active UAC2 stream clock source, if established.
    pub active_clock: Option<SoloStreamClock>,
    /// Active USB microframe packing, if established.
    pub active_packing: Option<UrbPacking>,
    /// Active ALSA period size in frames, if established.
    pub active_period_frames: Option<u32>,
    /// Mutable packet grouping updated by `IOC_SET_STREAM_TUNING`.
    pub packing: &'a mut UrbPacking,
    /// Capture stream request owner and lifecycle state.
    pub capture: &'a mut RequestOwner<'s, 6>,
    /// Playback stream request owner and lifecycle state.
    pub playback: &'a mut RequestOwner<'s, 6>,
    /// Next vendor protocol sequence number for this attachment.
    pub sequence: &'a mut u16,
    /// Last committed even telemetry generation.
    pub telemetry_generation: &'a mut u64,
    /// Current telemetry reset epoch.
    pub telemetry_epoch: &'a mut u64,
    /// Serialized USB and telemetry backend.
    pub backend: &'a mut B,
}

/// Validate and dispatch a v1 `/dev/scarlett0` `ioctl` request against one optional attachment.
///
/// # Errors
/// Rejects unknown commands (`ENOTTY`), invalid lengths or payloads (`EINVAL`), read-only access
/// to mutating commands (`EACCES`), detached or disconnecting attachments (`ENODEV`), faulted
/// state (`EIO`), busy or non-idle phases (`EBUSY`), unsupported capabilities or non-Solo devices
/// (`EOPNOTSUPP`), mismatched readback (`EREMOTEIO`), protocol errors (`EPROTO`), generation or
/// epoch exhaustion (`EOVERFLOW`), and backend transport failures.
pub fn dispatch_ioctl<B: SoloIoctlBackend>(
    cmd: u32,
    writable: bool,
    input: &[u8],
    attachment: Option<SoloIoctlAttachment<'_, '_, B>>,
) -> Result<IoctlReply, IoctlError<B::IoError>> {
    let _ = (cmd, writable, input, attachment);
    Err(IoctlError::UnknownCommand)
}

//! Unified `/dev/scarlett0` Linux `ioctl` request validation and host dispatch.

use super::{GetInfoError, SoloInfoSource, SwitchSequences, apply_control, get_controls, get_info};
use crate::SoloStreamClock;
use crate::clock_exchange::ClockReader;
use crate::lifecycle::Phase;
use crate::packing::UrbPacking;
use crate::requests::{
    RequestOwner,
    tuning::{TuningError, apply_solo_tuning},
};
use crate::switch_change::Outcome;
use crate::telemetry_sequence::{Publication, PublicationSequence};
use crate::vendor_exchange::Transport;
use audio_proto::{
    DeviceCaps,
    control_state::ControlState,
    device_info::DeviceInfo,
    ioctl::IoctlRequest,
    setter::{Control, ControlCmd, StreamTuning},
};

const EIO: i32 = -5;
const EACCES: i32 = -13;
const EBUSY: i32 = -16;
const ENODEV: i32 = -19;
const EINVAL: i32 = -22;
const ENOTTY: i32 = -25;
const EPROTO: i32 = -71;
const EOVERFLOW: i32 = -75;
const EOPNOTSUPP: i32 = -95;
const EREMOTEIO: i32 = -121;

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
        match self {
            Self::UnknownCommand => Some(ENOTTY),
            Self::InvalidInput => Some(EINVAL),
            Self::PermissionDenied => Some(EACCES),
            Self::Disconnected => Some(ENODEV),
            Self::Busy => Some(EBUSY),
            Self::Faulted => Some(EIO),
            Self::Unsupported => Some(EOPNOTSUPP),
            Self::ReadbackMismatch => Some(EREMOTEIO),
            Self::Protocol => Some(EPROTO),
            Self::Overflow => Some(EOVERFLOW),
            Self::Transport(_) => None,
        }
    }

    /// Convert this error into a negative Linux errno, mapping backend errors via `map_transport`.
    #[must_use]
    pub fn into_negative_errno(self, map_transport: impl FnOnce(E) -> i32) -> i32 {
        if let Self::Transport(error) = self {
            map_transport(error)
        } else {
            self.code_errno().unwrap_or(ENOTTY)
        }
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
        match self {
            Self::Info(info) => info.as_bytes(),
            Self::Controls(controls) => controls.as_bytes(),
            Self::ControlApplied | Self::TuningApplied | Self::TelemetryReset(_) => &[],
        }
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

const fn is_disconnected(phase: Phase) -> bool {
    matches!(phase, Phase::Detached | Phase::Disconnecting)
}

const fn is_unavailable(phase: Phase) -> bool {
    matches!(phase, Phase::Probing | Phase::Suspending | Phase::Suspended)
}

fn check_operational<E>(rx: Phase, tx: Phase) -> Result<(), IoctlError<E>> {
    if rx == Phase::Faulted || tx == Phase::Faulted {
        return Err(IoctlError::Faulted);
    }
    if is_unavailable(rx) || is_unavailable(tx) {
        return Err(IoctlError::Busy);
    }
    Ok(())
}

const fn next_seq(sequence: &mut u16) -> u16 {
    let current = *sequence;
    *sequence = current.wrapping_add(1);
    current
}

fn dispatch_get_info<B: SoloIoctlBackend>(
    rx: Phase,
    tx: Phase,
    att: &mut SoloIoctlAttachment<'_, '_, B>,
) -> Result<IoctlReply, IoctlError<B::IoError>> {
    check_operational(rx, tx)?;
    let info = get_info(Some(SoloInfoSource {
        usb_ids: att.usb_ids,
        high_speed: att.high_speed,
        caps: att.caps,
        active_clock: att.active_clock,
        active_packing: att.active_packing,
        active_period_frames: att.active_period_frames,
        reader: att.backend,
    }))
    .map_err(|err| match err {
        GetInfoError::Disconnected => IoctlError::Disconnected,
        GetInfoError::UnsupportedDevice => IoctlError::Unsupported,
        GetInfoError::Clock(io) => IoctlError::Transport(io),
    })?;
    Ok(IoctlReply::Info(info))
}

fn dispatch_get_controls<B: SoloIoctlBackend>(
    rx: Phase,
    tx: Phase,
    att: &mut SoloIoctlAttachment<'_, '_, B>,
) -> Result<IoctlReply, IoctlError<B::IoError>> {
    check_operational(rx, tx)?;
    let state = get_controls(
        att.caps,
        att.vendor_interface,
        || next_seq(att.sequence),
        att.backend,
    )
    .map_err(IoctlError::Transport)?;
    Ok(IoctlReply::Controls(state))
}

fn dispatch_set_control<B: SoloIoctlBackend>(
    rx: Phase,
    tx: Phase,
    input: &[u8],
    att: &mut SoloIoctlAttachment<'_, '_, B>,
) -> Result<IoctlReply, IoctlError<B::IoError>> {
    let (control, enabled) = ControlCmd::decode(input).ok_or(IoctlError::InvalidInput)?;
    check_operational(rx, tx)?;
    if !control.supported_by(att.caps) {
        return Err(IoctlError::Unsupported);
    }
    let sequences = match control {
        Control::DirectMonitor => SwitchSequences {
            prior: 0,
            upload: next_seq(att.sequence),
            activation: next_seq(att.sequence),
            readback: next_seq(att.sequence),
        },
        Control::Air | Control::Inst => SwitchSequences {
            prior: next_seq(att.sequence),
            upload: next_seq(att.sequence),
            activation: next_seq(att.sequence),
            readback: next_seq(att.sequence),
        },
    };
    match apply_control(
        (control, enabled),
        att.caps,
        att.vendor_interface,
        sequences,
        att.backend,
    )
    .map_err(IoctlError::Transport)?
    {
        Outcome::Observed(observed) if observed == enabled => Ok(IoctlReply::ControlApplied),
        Outcome::Observed(_) => Err(IoctlError::ReadbackMismatch),
        Outcome::Unknown | Outcome::Unsupported => Err(IoctlError::Protocol),
    }
}

fn dispatch_set_tuning<B: SoloIoctlBackend>(
    rx: Phase,
    tx: Phase,
    input: &[u8],
    att: &mut SoloIoctlAttachment<'_, '_, B>,
) -> Result<IoctlReply, IoctlError<B::IoError>> {
    if StreamTuning::decode(input).is_none() {
        return Err(IoctlError::InvalidInput);
    }
    check_operational(rx, tx)?;
    apply_solo_tuning(input, att.packing, att.capture, att.playback).map_err(|err| match err {
        TuningError::InvalidPayload => IoctlError::InvalidInput,
        TuningError::Disconnected => IoctlError::Disconnected,
        TuningError::NotIdle => IoctlError::Busy,
    })?;
    Ok(IoctlReply::TuningApplied)
}

fn dispatch_reset_telemetry<B: SoloIoctlBackend>(
    rx: Phase,
    tx: Phase,
    att: &mut SoloIoctlAttachment<'_, '_, B>,
) -> Result<IoctlReply, IoctlError<B::IoError>> {
    check_operational(rx, tx)?;
    let next = Publication::Reset
        .next(*att.telemetry_generation, *att.telemetry_epoch)
        .ok_or(IoctlError::Overflow)?;
    att.backend
        .publish_telemetry_reset(next)
        .map_err(IoctlError::Transport)?;
    *att.telemetry_generation = next.stable;
    *att.telemetry_epoch = next.epoch;
    Ok(IoctlReply::TelemetryReset(next))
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
    let req = IoctlRequest::decode(cmd).ok_or(IoctlError::UnknownCommand)?;
    if input.len() != req.input_size() {
        return Err(IoctlError::InvalidInput);
    }
    if req.requires_write() && !writable {
        return Err(IoctlError::PermissionDenied);
    }
    let mut att = attachment.ok_or(IoctlError::Disconnected)?;
    let rx = att.capture.lifecycle().phase();
    let tx = att.playback.lifecycle().phase();
    if is_disconnected(rx) || is_disconnected(tx) {
        return Err(IoctlError::Disconnected);
    }
    match req {
        IoctlRequest::GetInfo => dispatch_get_info(rx, tx, &mut att),
        IoctlRequest::GetControls => dispatch_get_controls(rx, tx, &mut att),
        IoctlRequest::SetControl => dispatch_set_control(rx, tx, input, &mut att),
        IoctlRequest::SetStreamTuning => dispatch_set_tuning(rx, tx, input, &mut att),
        IoctlRequest::ResetTelemetry => dispatch_reset_telemetry(rx, tx, &mut att),
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::lifecycle::Event;
    use crate::requests::StreamIdentity;
    use audio_proto::ioctl::{
        IOC_GET_CONTROLS, IOC_GET_INFO, IOC_RESET_TELEMETRY, IOC_SET_CONTROL, IOC_SET_STREAM_TUNING,
    };

    fn owner_in(id: &mut StreamIdentity, phase: Phase) -> RequestOwner<'_, 6> {
        let mut owner = id.requests::<6>();
        let ok = match phase {
            Phase::Detached => true,
            Phase::Probing => owner.apply(Event::Probe),
            Phase::Idle => owner.apply(Event::Probe) && owner.apply(Event::ProbeReady),
            Phase::Prepared => {
                owner.apply(Event::Probe)
                    && owner.apply(Event::ProbeReady)
                    && owner.apply(Event::Prepare)
            }
            Phase::Running => {
                owner.apply(Event::Probe)
                    && owner.apply(Event::ProbeReady)
                    && owner.apply(Event::Prepare)
                    && owner.apply(Event::Start)
            }
            Phase::Stopping => {
                owner.apply(Event::Probe)
                    && owner.apply(Event::ProbeReady)
                    && owner.apply(Event::Prepare)
                    && owner.apply(Event::Stop)
            }
            Phase::Suspending => {
                owner.apply(Event::Probe)
                    && owner.apply(Event::ProbeReady)
                    && owner.apply(Event::Suspend)
            }
            Phase::Suspended => {
                owner.apply(Event::Probe)
                    && owner.apply(Event::ProbeReady)
                    && owner.apply(Event::Suspend)
                    && owner.apply(Event::Drained)
            }
            Phase::Recovering => {
                owner.apply(Event::Probe)
                    && owner.apply(Event::ProbeReady)
                    && owner.apply(Event::Prepare)
                    && owner.apply(Event::Start)
                    && owner.apply(Event::Xrun)
            }
            Phase::Disconnecting => {
                owner.apply(Event::Probe)
                    && owner.apply(Event::ProbeReady)
                    && owner.apply(Event::Disconnect)
            }
            Phase::Faulted => {
                owner.apply(Event::Probe)
                    && owner.apply(Event::ProbeReady)
                    && owner.apply(Event::Suspend)
                    && owner.apply(Event::Drained)
                    && owner.apply(Event::RestoreFailed)
            }
        };
        assert!(ok && owner.lifecycle().phase() == phase);
        owner
    }

    struct GateBackend {
        calls: usize,
        clock_reply: Result<[u8; 4], i32>,
        reset_result: Result<(), i32>,
        transport_err: i32,
    }

    impl ClockReader for GateBackend {
        type Error = i32;

        fn read(&mut self, _: [u8; 8]) -> Result<&[u8], i32> {
            self.calls += 1;
            self.clock_reply
                .as_ref()
                .map(|b| b.as_slice())
                .map_err(|&e| e)
        }
    }

    impl<const N: usize> Transport<N> for GateBackend {
        type Error = i32;

        fn send(&mut self, _: [u8; 8], _: &[u8; N]) -> Result<usize, i32> {
            self.calls += 1;
            Err(self.transport_err)
        }

        fn wait_for_ack(&mut self) -> Result<(), i32> {
            self.calls += 1;
            Err(self.transport_err)
        }

        fn receive(&mut self, _: [u8; 8]) -> Result<&[u8], i32> {
            self.calls += 1;
            Err(self.transport_err)
        }
    }

    impl SoloIoctlBackend for GateBackend {
        type IoError = i32;

        fn publish_telemetry_reset(&mut self, _: PublicationSequence) -> Result<(), i32> {
            self.calls += 1;
            self.reset_result
        }
    }

    #[kani::proof]
    #[kani::unwind(18)]
    fn ioctl_gates_reject_without_side_effects_and_map_errnos() {
        let raw_err: i32 = kani::any();
        let variant: u8 = kani::any();
        kani::assume(variant <= 10);
        let (err, expected_code, expected_neg) = match variant {
            0 => (IoctlError::UnknownCommand, Some(ENOTTY), ENOTTY),
            1 => (IoctlError::InvalidInput, Some(EINVAL), EINVAL),
            2 => (IoctlError::PermissionDenied, Some(EACCES), EACCES),
            3 => (IoctlError::Disconnected, Some(ENODEV), ENODEV),
            4 => (IoctlError::Busy, Some(EBUSY), EBUSY),
            5 => (IoctlError::Faulted, Some(EIO), EIO),
            6 => (IoctlError::Unsupported, Some(EOPNOTSUPP), EOPNOTSUPP),
            7 => (IoctlError::ReadbackMismatch, Some(EREMOTEIO), EREMOTEIO),
            8 => (IoctlError::Protocol, Some(EPROTO), EPROTO),
            9 => (IoctlError::Overflow, Some(EOVERFLOW), EOVERFLOW),
            _ => (IoctlError::Transport(raw_err), None, raw_err),
        };
        assert_eq!(err.code_errno(), expected_code);
        assert_eq!(err.into_negative_errno(|e| e), expected_neg);

        let cmd_sel: u8 = kani::any();
        let cmd = match cmd_sel {
            0 => IOC_GET_INFO,
            1 => IOC_GET_CONTROLS,
            2 => IOC_SET_CONTROL,
            3 => IOC_SET_STREAM_TUNING,
            4 => IOC_RESET_TELEMETRY,
            _ => kani::any(),
        };
        let writable: bool = kani::any();
        let bytes: [u8; 17] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        let input = &bytes[..len];
        let present: bool = kani::any();

        let rx_phase: Phase = kani::any();
        let tx_phase: Phase = kani::any();
        let mut rx_id = StreamIdentity::default();
        let mut tx_id = StreamIdentity::default();
        let mut capture = owner_in(&mut rx_id, rx_phase);
        let mut playback = owner_in(&mut tx_id, tx_phase);

        let usb_ids: (u16, u16) = kani::any();
        let high_speed: bool = kani::any();
        let caps = DeviceCaps(kani::any());
        let init_packing: UrbPacking = kani::any();
        let mut packing = init_packing;
        let init_seq: u16 = kani::any();
        let mut sequence = init_seq;
        let init_gen: u64 = kani::any();
        let mut generation = init_gen;
        let init_epoch: u64 = kani::any();
        let mut epoch = init_epoch;
        let has_clock: bool = kani::any();
        let mut backend = GateBackend {
            calls: 0,
            clock_reply: kani::any(),
            reset_result: kani::any(),
            transport_err: kani::any(),
        };

        let result = dispatch_ioctl(
            cmd,
            writable,
            input,
            present.then(|| SoloIoctlAttachment {
                usb_ids,
                high_speed,
                caps,
                vendor_interface: 3,
                active_clock: has_clock.then_some(SoloStreamClock {
                    control_interface: 0,
                    source_id: 0x29,
                    source_controls: 7,
                }),
                active_packing: Some(init_packing),
                active_period_frames: Some(32),
                packing: &mut packing,
                capture: &mut capture,
                playback: &mut playback,
                sequence: &mut sequence,
                telemetry_generation: &mut generation,
                telemetry_epoch: &mut epoch,
                backend: &mut backend,
            }),
        );

        let decoded = IoctlRequest::decode(cmd);
        let disconnected = !present || is_disconnected(rx_phase) || is_disconnected(tx_phase);
        let faulted = rx_phase == Phase::Faulted || tx_phase == Phase::Faulted;
        let busy = is_unavailable(rx_phase) || is_unavailable(tx_phase);

        let mut expect_zero_io = false;
        if decoded.is_none() {
            assert!(matches!(result, Err(IoctlError::UnknownCommand)));
            expect_zero_io = true;
        } else if let Some(req) = decoded {
            if input.len() != req.input_size() {
                assert!(matches!(result, Err(IoctlError::InvalidInput)));
                expect_zero_io = true;
            } else if req.requires_write() && !writable {
                assert!(matches!(result, Err(IoctlError::PermissionDenied)));
                expect_zero_io = true;
            } else if disconnected {
                assert!(matches!(result, Err(IoctlError::Disconnected)));
                expect_zero_io = true;
            } else {
                match req {
                    IoctlRequest::GetInfo => {
                        if faulted {
                            assert!(matches!(result, Err(IoctlError::Faulted)));
                            expect_zero_io = true;
                        } else if busy {
                            assert!(matches!(result, Err(IoctlError::Busy)));
                            expect_zero_io = true;
                        } else if usb_ids != (0x1235, 0x8211) || !high_speed {
                            assert!(matches!(result, Err(IoctlError::Unsupported)));
                            expect_zero_io = true;
                        }
                    }
                    IoctlRequest::GetControls => {
                        if faulted {
                            assert!(matches!(result, Err(IoctlError::Faulted)));
                            expect_zero_io = true;
                        } else if busy {
                            assert!(matches!(result, Err(IoctlError::Busy)));
                            expect_zero_io = true;
                        }
                    }
                    IoctlRequest::SetControl => match ControlCmd::decode(input) {
                        None => {
                            assert!(matches!(result, Err(IoctlError::InvalidInput)));
                            expect_zero_io = true;
                        }
                        Some((ctl, _)) if faulted => {
                            let _ = ctl;
                            assert!(matches!(result, Err(IoctlError::Faulted)));
                            expect_zero_io = true;
                        }
                        Some((ctl, _)) if busy => {
                            let _ = ctl;
                            assert!(matches!(result, Err(IoctlError::Busy)));
                            expect_zero_io = true;
                        }
                        Some((ctl, _)) if !ctl.supported_by(caps) => {
                            assert!(matches!(result, Err(IoctlError::Unsupported)));
                            expect_zero_io = true;
                        }
                        Some(_) => {}
                    },
                    IoctlRequest::SetStreamTuning => {
                        expect_zero_io = true;
                        match StreamTuning::decode(input) {
                            None => assert!(matches!(result, Err(IoctlError::InvalidInput))),
                            Some(_) if faulted => {
                                assert!(matches!(result, Err(IoctlError::Faulted)))
                            }
                            Some((_, _)) if rx_phase != Phase::Idle || tx_phase != Phase::Idle => {
                                assert!(matches!(result, Err(IoctlError::Busy)));
                            }
                            Some((group, depth)) => {
                                assert!(matches!(result, Ok(IoctlReply::TuningApplied)));
                                assert_eq!(u32::from(packing.microframes()), group);
                                assert!(
                                    capture.apply(Event::Prepare) && capture.apply(Event::Start)
                                );
                                for slot in 0..depth as usize {
                                    assert!(capture.reserve(slot).is_some());
                                }
                                assert!(capture.reserve(depth as usize).is_none());
                            }
                        }
                    }
                    IoctlRequest::ResetTelemetry => {
                        if faulted {
                            assert!(matches!(result, Err(IoctlError::Faulted)));
                            expect_zero_io = true;
                        } else if busy {
                            assert!(matches!(result, Err(IoctlError::Busy)));
                            expect_zero_io = true;
                        } else {
                            let planned = Publication::Reset.next(init_gen, init_epoch);
                            match (planned, backend.reset_result) {
                                (None, _) => {
                                    assert!(matches!(result, Err(IoctlError::Overflow)));
                                    expect_zero_io = true;
                                }
                                (Some(_), Err(e)) => {
                                    assert_eq!(
                                        result.as_ref().err().copied(),
                                        Some(IoctlError::Transport(e))
                                    );
                                    assert_eq!((generation, epoch), (init_gen, init_epoch));
                                }
                                (Some(next), Ok(())) => {
                                    assert!(matches!(
                                        result,
                                        Ok(IoctlReply::TelemetryReset(seq)) if seq == next
                                    ));
                                    assert_eq!((generation, epoch), (next.stable, next.epoch));
                                }
                            }
                        }
                    }
                }
            }
        }

        if expect_zero_io {
            assert_eq!(backend.calls, 0);
            assert_eq!(sequence, init_seq);
            assert_eq!((generation, epoch), (init_gen, init_epoch));
            if !matches!(result, Ok(IoctlReply::TuningApplied)) {
                assert_eq!(packing, init_packing);
            }
        }

        kani::cover!(matches!(result, Err(IoctlError::UnknownCommand)));
        kani::cover!(matches!(result, Err(IoctlError::InvalidInput)));
        kani::cover!(matches!(result, Err(IoctlError::PermissionDenied)));
        kani::cover!(matches!(result, Err(IoctlError::Disconnected)));
        kani::cover!(matches!(result, Err(IoctlError::Faulted)));
        kani::cover!(matches!(result, Err(IoctlError::Busy)));
        kani::cover!(matches!(result, Err(IoctlError::Unsupported)));
        kani::cover!(matches!(result, Err(IoctlError::Overflow)));
        kani::cover!(matches!(result, Ok(IoctlReply::TuningApplied)));
        kani::cover!(matches!(result, Ok(IoctlReply::TelemetryReset(_))));
        kani::cover!(matches!(result, Ok(IoctlReply::Info(_))));
    }

    struct ControlBackend {
        vendor_interface: u8,
        expected_seqs: [u16; 4],
        reg_written: bool,
        msd_written: bool,
        reads_seen: usize,
        writes_seen: usize,
        send_count: usize,
        fail_kind: u8,
        fail_step: usize,
        fail_err: i32,
        read_bytes: [u8; 4],
        stale_read: bool,
        reply: [u8; 17],
        reply_len: usize,
    }

    impl ClockReader for ControlBackend {
        type Error = i32;

        fn read(&mut self, _: [u8; 8]) -> Result<&[u8], i32> {
            Err(-22)
        }
    }

    impl<const N: usize> Transport<N> for ControlBackend {
        type Error = i32;

        fn send(&mut self, setup: [u8; 8], frame: &[u8; N]) -> Result<usize, i32> {
            assert_eq!(setup[4], self.vendor_interface);
            let step = self.send_count;
            let op = frame[0];
            let arg = frame[16];
            let seq = u16::from_le_bytes([frame[6], frame[7]]);
            assert_eq!(seq, self.expected_seqs[step]);
            self.send_count += 1;
            if op == 1 {
                self.writes_seen += 1;
                self.reg_written = true;
                if arg == 4 {
                    self.msd_written = true;
                }
            } else if op == 0 {
                self.reads_seen += 1;
            }
            if self.fail_kind == 1 && step == self.fail_step {
                return Err(self.fail_err);
            }
            let rseq = if self.stale_read && op == 0 && step == self.fail_step {
                seq.wrapping_add(1)
            } else {
                seq
            };
            let [lo, hi] = rseq.to_le_bytes();
            let byte = self.read_bytes[step];
            self.reply = [
                op,
                0,
                0x80,
                0,
                u8::from(op == 0),
                0,
                lo,
                hi,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                byte,
            ];
            self.reply_len = 16 + usize::from(op == 0);
            Ok(N)
        }

        fn wait_for_ack(&mut self) -> Result<(), i32> {
            if self.fail_kind == 2 && self.send_count.checked_sub(1) == Some(self.fail_step) {
                return Err(self.fail_err);
            }
            Ok(())
        }

        fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], i32> {
            assert_eq!(setup[4], self.vendor_interface);
            if self.fail_kind == 3 && self.send_count.checked_sub(1) == Some(self.fail_step) {
                return Err(self.fail_err);
            }
            Ok(&self.reply[..self.reply_len])
        }
    }

    impl SoloIoctlBackend for ControlBackend {
        type IoError = i32;

        fn publish_telemetry_reset(&mut self, _: PublicationSequence) -> Result<(), i32> {
            Err(-22)
        }
    }

    #[kani::proof]
    #[kani::unwind(32)]
    fn ioctl_control_paths_preserve_readback_and_sequences() {
        let mut rx_id = StreamIdentity::default();
        let mut tx_id = StreamIdentity::default();
        let mut capture = owner_in(&mut rx_id, Phase::Idle);
        let mut playback = owner_in(&mut tx_id, Phase::Idle);
        let mut packing = UrbPacking::Four;
        let mut generation = 0_u64;
        let mut epoch = 0_u64;

        let caps = DeviceCaps(kani::any());
        let init_seq: u16 = kani::any();
        let mut sequence = init_seq;
        let expected_seqs = [
            init_seq,
            init_seq.wrapping_add(1),
            init_seq.wrapping_add(2),
            init_seq.wrapping_add(3),
        ];

        // 1. IOC_SET_CONTROL path
        let control: Control = kani::any();
        let enabled: bool = kani::any();
        let cmd = ControlCmd::new(control, enabled);
        let mut backend = ControlBackend {
            vendor_interface: 3,
            expected_seqs,
            reg_written: false,
            msd_written: false,
            reads_seen: 0,
            writes_seen: 0,
            send_count: 0,
            fail_kind: kani::any(),
            fail_step: kani::any(),
            fail_err: kani::any(),
            read_bytes: kani::any(),
            stale_read: kani::any(),
            reply: [0; 17],
            reply_len: 0,
        };
        let set_res = dispatch_ioctl(
            IOC_SET_CONTROL,
            true,
            cmd.as_bytes(),
            Some(SoloIoctlAttachment {
                usb_ids: (0x1235, 0x8211),
                high_speed: true,
                caps,
                vendor_interface: 3,
                active_clock: None,
                active_packing: None,
                active_period_frames: None,
                packing: &mut packing,
                capture: &mut capture,
                playback: &mut playback,
                sequence: &mut sequence,
                telemetry_generation: &mut generation,
                telemetry_epoch: &mut epoch,
                backend: &mut backend,
            }),
        );
        assert!(!backend.msd_written);
        let expected_seq_count = if !control.supported_by(caps) {
            assert_eq!(backend.send_count, 0);
            assert!(matches!(set_res, Err(IoctlError::Unsupported)));
            0_u16
        } else if control == Control::DirectMonitor {
            3
        } else {
            4
        };
        assert_eq!(sequence, init_seq.wrapping_add(expected_seq_count));

        // 2. IOC_GET_CONTROLS path (never writes MSD or any register)
        let get_init_seq: u16 = kani::any();
        let mut get_seq = get_init_seq;
        let get_expected_seqs = [
            get_init_seq,
            get_init_seq.wrapping_add(1),
            get_init_seq.wrapping_add(2),
            get_init_seq.wrapping_add(3),
        ];
        let mut get_backend = ControlBackend {
            vendor_interface: 3,
            expected_seqs: get_expected_seqs,
            reg_written: false,
            msd_written: false,
            reads_seen: 0,
            writes_seen: 0,
            send_count: 0,
            fail_kind: kani::any(),
            fail_step: kani::any(),
            fail_err: kani::any(),
            read_bytes: kani::any(),
            stale_read: kani::any(),
            reply: [0; 17],
            reply_len: 0,
        };
        let get_res = dispatch_ioctl(
            IOC_GET_CONTROLS,
            false,
            &[],
            Some(SoloIoctlAttachment {
                usb_ids: (0x1235, 0x8211),
                high_speed: true,
                caps,
                vendor_interface: 3,
                active_clock: None,
                active_packing: None,
                active_period_frames: None,
                packing: &mut packing,
                capture: &mut capture,
                playback: &mut playback,
                sequence: &mut get_seq,
                telemetry_generation: &mut generation,
                telemetry_epoch: &mut epoch,
                backend: &mut get_backend,
            }),
        );
        assert!(!get_backend.reg_written);
        assert!(!get_backend.msd_written);
        let supported_reads = (caps.0 & 15).count_ones() as u16;
        if get_res.is_ok() {
            assert_eq!(get_seq, get_init_seq.wrapping_add(supported_reads));
            assert_eq!(get_backend.reads_seen, usize::from(supported_reads));
        } else {
            assert_eq!(
                get_seq,
                get_init_seq.wrapping_add(get_backend.send_count as u16)
            );
        }

        kani::cover!(matches!(set_res, Ok(IoctlReply::ControlApplied)));
        kani::cover!(matches!(set_res, Err(IoctlError::Unsupported)));
        kani::cover!(matches!(set_res, Err(IoctlError::ReadbackMismatch)));
        kani::cover!(matches!(set_res, Err(IoctlError::Protocol)));
        kani::cover!(matches!(set_res, Err(IoctlError::Transport(_))));
        kani::cover!(matches!(get_res, Ok(IoctlReply::Controls(_))) && (caps.0 & 15) == 15);
        kani::cover!(matches!(get_res, Ok(IoctlReply::Controls(_))) && (caps.0 & 15) == 8);
        kani::cover!(matches!(get_res, Err(IoctlError::Transport(_))));
    }
}

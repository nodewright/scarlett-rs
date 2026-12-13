use audio_core::SoloStreamClock;
use audio_core::clock_exchange::ClockReader;
use audio_core::control_dispatch::{
    IoctlError, IoctlReply, SoloIoctlAttachment, SoloIoctlBackend, dispatch_ioctl,
};
use audio_core::easy_start::{Action, Backend as EasyStartBackend, Outcome as EasyStartOutcome};
use audio_core::lifecycle::{Event, Phase};
use audio_core::packing::UrbPacking;
use audio_core::requests::{RequestOwner, StreamIdentity};
use audio_core::telemetry_sequence::PublicationSequence;
use audio_core::vendor_exchange::Transport;
use audio_proto::{
    CAP_DIRECT_MONITOR, CAP_INST_HIZ, CAP_MIC_AIR, CAP_MSD_MODE_LOCK, DeviceCaps,
    control_state::{ControlReadback, ControlState},
    device_info::DeviceInfo,
    ioctl::{
        IOC_GET_CONTROLS, IOC_GET_INFO, IOC_RESET_TELEMETRY, IOC_SET_CONTROL, IOC_SET_STREAM_TUNING,
    },
    setter::{Control, ControlCmd, StreamTuning},
};

const ALL_SOLO_CAPS: DeviceCaps =
    DeviceCaps(CAP_MIC_AIR | CAP_INST_HIZ | CAP_DIRECT_MONITOR | CAP_MSD_MODE_LOCK);

#[derive(Clone, Debug, Eq, PartialEq)]
enum EventLog {
    Clock([u8; 8]),
    Send(u8, u8, u16, Option<u8>, usize),
    Ack,
    Receive([u8; 8]),
    Reset(PublicationSequence),
}

struct FakeBackend {
    rate_hz: u32,
    regs: [u8; 10],
    events: Vec<EventLog>,
    clock_err: Option<i32>,
    send_err: Option<i32>,
    ack_err: Option<i32>,
    recv_err: Option<i32>,
    reset_err: Option<i32>,
    ignore_write: bool,
    stale_readback: bool,
    noncanonical_readback: Option<(u8, u8)>,
    pending_reply: Vec<u8>,
}

impl FakeBackend {
    fn new() -> Self {
        let mut regs = [0; 10];
        regs[9] = 0xa4; // Air off, neighbor bits preserved
        regs[8] = 0xba; // Inst off, neighbor bits preserved
        regs[7] = 0x00; // Direct Monitor off
        regs[4] = 0x00; // MSD disabled
        Self {
            rate_hz: 48_000,
            regs,
            events: Vec::new(),
            clock_err: None,
            send_err: None,
            ack_err: None,
            recv_err: None,
            reset_err: None,
            ignore_write: false,
            stale_readback: false,
            noncanonical_readback: None,
            pending_reply: Vec::new(),
        }
    }

    fn clear_events(&mut self) {
        self.events.clear();
    }
}

impl ClockReader for FakeBackend {
    type Error = i32;

    fn read(&mut self, setup: [u8; 8]) -> Result<&[u8], i32> {
        self.events.push(EventLog::Clock(setup));
        if let Some(err) = self.clock_err {
            return Err(err);
        }
        self.pending_reply.clear();
        self.pending_reply
            .extend_from_slice(&self.rate_hz.to_le_bytes());
        Ok(&self.pending_reply)
    }
}

impl<const N: usize> Transport<N> for FakeBackend {
    type Error = i32;

    fn send(&mut self, setup: [u8; 8], frame: &[u8; N]) -> Result<usize, i32> {
        assert_eq!(setup, [0x21, 2, 0, 0, 3, 0, u8::try_from(N).unwrap(), 0]);
        let op = frame[0];
        let reg = frame[16];
        let seq = u16::from_le_bytes([frame[6], frame[7]]);
        let val = frame.get(24).copied();
        self.events.push(EventLog::Send(op, reg, seq, val, N));
        if let Some(err) = self.send_err {
            return Err(err);
        }
        self.pending_reply.clear();
        match op {
            0 => {
                let mut rseq = seq;
                if self.stale_readback {
                    rseq = rseq.wrapping_add(1);
                }
                let [lo, hi] = rseq.to_le_bytes();
                let mut byte = self.regs[usize::from(reg)];
                if let Some((target, bad)) = self.noncanonical_readback
                    && target == reg
                {
                    byte = bad;
                }
                self.pending_reply.extend_from_slice(&[
                    0, 0, 0x80, 0, 1, 0, lo, hi, 0, 0, 0, 0, 0, 0, 0, 0, byte,
                ]);
            }
            1 => {
                if !self.ignore_write {
                    self.regs[usize::from(reg)] = val.unwrap();
                }
                let [lo, hi] = seq.to_le_bytes();
                self.pending_reply
                    .extend_from_slice(&[1, 0, 0x80, 0, 0, 0, lo, hi, 0, 0, 0, 0, 0, 0, 0, 0]);
            }
            2 => {
                let [lo, hi] = seq.to_le_bytes();
                self.pending_reply
                    .extend_from_slice(&[2, 0, 0x80, 0, 0, 0, lo, hi, 0, 0, 0, 0, 0, 0, 0, 0]);
            }
            _ => panic!("unexpected vendor opcode {op}"),
        }
        Ok(N)
    }

    fn wait_for_ack(&mut self) -> Result<(), i32> {
        self.events.push(EventLog::Ack);
        if let Some(err) = self.ack_err {
            return Err(err);
        }
        Ok(())
    }

    fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], i32> {
        self.events.push(EventLog::Receive(setup));
        if let Some(err) = self.recv_err {
            return Err(err);
        }
        Ok(&self.pending_reply)
    }
}

impl SoloIoctlBackend for FakeBackend {
    type IoError = i32;

    fn publish_telemetry_reset(&mut self, next: PublicationSequence) -> Result<(), i32> {
        self.events.push(EventLog::Reset(next));
        if let Some(err) = self.reset_err {
            return Err(err);
        }
        Ok(())
    }
}

fn owner_in(id: &mut StreamIdentity, phase: Phase) -> RequestOwner<'_, 6> {
    let mut owner = id.requests::<6>();
    let events: &[Event] = match phase {
        Phase::Detached => &[],
        Phase::Probing => &[Event::Probe],
        Phase::Idle => &[Event::Probe, Event::ProbeReady],
        Phase::Prepared => &[Event::Probe, Event::ProbeReady, Event::Prepare],
        Phase::Running => &[
            Event::Probe,
            Event::ProbeReady,
            Event::Prepare,
            Event::Start,
        ],
        Phase::Stopping => &[Event::Probe, Event::ProbeReady, Event::Prepare, Event::Stop],
        Phase::Suspending => &[Event::Probe, Event::ProbeReady, Event::Suspend],
        Phase::Suspended => &[
            Event::Probe,
            Event::ProbeReady,
            Event::Suspend,
            Event::Drained,
        ],
        Phase::Recovering => &[
            Event::Probe,
            Event::ProbeReady,
            Event::Prepare,
            Event::Start,
            Event::Xrun,
        ],
        Phase::Disconnecting => &[Event::Probe, Event::ProbeReady, Event::Disconnect],
        Phase::Faulted => &[
            Event::Probe,
            Event::ProbeReady,
            Event::Suspend,
            Event::Drained,
            Event::RestoreFailed,
        ],
    };
    for &event in events {
        assert!(owner.apply(event));
    }
    assert_eq!(owner.lifecycle().phase(), phase);
    owner
}

struct State<'a, 's> {
    usb_ids: (u16, u16),
    high_speed: bool,
    caps: DeviceCaps,
    packing: UrbPacking,
    capture: RequestOwner<'s, 6>,
    playback: RequestOwner<'s, 6>,
    sequence: u16,
    generation: u64,
    epoch: u64,
    backend: &'a mut FakeBackend,
}

impl<'a, 's> State<'a, 's> {
    fn new(
        capture: RequestOwner<'s, 6>,
        playback: RequestOwner<'s, 6>,
        backend: &'a mut FakeBackend,
    ) -> Self {
        Self {
            usb_ids: (0x1235, 0x8211),
            high_speed: true,
            caps: ALL_SOLO_CAPS,
            packing: UrbPacking::Four,
            capture,
            playback,
            sequence: 1,
            generation: 0,
            epoch: 0,
            backend,
        }
    }

    fn call(
        &mut self,
        cmd: u32,
        writable: bool,
        input: &[u8],
    ) -> Result<IoctlReply, IoctlError<i32>> {
        let attachment = SoloIoctlAttachment {
            usb_ids: self.usb_ids,
            high_speed: self.high_speed,
            caps: self.caps,
            vendor_interface: 3,
            active_clock: Some(SoloStreamClock {
                control_interface: 0,
                source_id: 0x29,
                source_controls: 7,
            }),
            active_packing: Some(self.packing),
            active_period_frames: Some(32),
            packing: &mut self.packing,
            capture: &mut self.capture,
            playback: &mut self.playback,
            sequence: &mut self.sequence,
            telemetry_generation: &mut self.generation,
            telemetry_epoch: &mut self.epoch,
            backend: self.backend,
        };
        dispatch_ioctl(cmd, writable, input, Some(attachment))
    }
}

fn assert_rejects_clean(
    state: &mut State<'_, '_>,
    cmd: u32,
    writable: bool,
    input: &[u8],
    expected: IoctlError<i32>,
    errno: i32,
) {
    let seq = state.sequence;
    let pack = state.packing;
    let generation = state.generation;
    let epoch = state.epoch;
    state.backend.clear_events();
    let err = state.call(cmd, writable, input).err().unwrap();
    assert_eq!(err, expected);
    assert_eq!(err.into_negative_errno(|e| e), errno);
    assert_eq!(state.backend.events, [] as [EventLog; 0]);
    assert_eq!(
        (state.sequence, state.packing, state.generation, state.epoch),
        (seq, pack, generation, epoch)
    );
}

fn check_happy_paths(state: &mut State<'_, '_>) {
    let reply = state.call(IOC_GET_INFO, false, &[]);
    assert!(
        matches!(reply, Ok(IoctlReply::Info(_))),
        "IOC_GET_INFO must return initialized v1 DeviceInfo"
    );
    let reply = reply.unwrap();
    let info_bytes = reply.output_bytes();
    assert_eq!(info_bytes.len(), 64);
    let fields = DeviceInfo::decode(info_bytes).unwrap();
    assert_eq!(fields.rate_hz, Some(48_000));
    assert_eq!(fields.nr_packs, Some(4));
    assert_eq!(fields.period_frames, Some(32));

    state.backend.regs[4] = 1; // MSD enabled -> msd_disabled = Some(false)
    let start_seq = state.sequence;
    let controls = state.call(IOC_GET_CONTROLS, false, &[]).unwrap();
    assert_eq!(controls.output_bytes().len(), 32);
    assert_eq!(
        ControlState::decode(controls.output_bytes()),
        Some(ControlReadback {
            air_enabled: Some(false),
            inst_enabled: Some(false),
            direct_monitor_enabled: Some(false),
            msd_disabled: Some(false),
        })
    );
    assert_eq!(state.sequence, start_seq + 4);
    assert!(
        state
            .backend
            .events
            .iter()
            .all(|e| !matches!(e, EventLog::Send(1, 4, ..)))
    );

    // Partial capabilities read only supported registers and consume only exact sequences.
    state.caps = DeviceCaps(CAP_MIC_AIR | CAP_MSD_MODE_LOCK);
    let partial_seq = state.sequence;
    let partial = state.call(IOC_GET_CONTROLS, false, &[]).unwrap();
    assert_eq!(
        ControlState::decode(partial.output_bytes()),
        Some(ControlReadback {
            air_enabled: Some(false),
            inst_enabled: None,
            direct_monitor_enabled: None,
            msd_disabled: Some(false),
        })
    );
    assert_eq!(state.sequence, partial_seq + 2);
    state.caps = ALL_SOLO_CAPS;

    for (control, reg, expected_seqs, after_on, after_off) in [
        (Control::Air, 9_usize, 4_u16, 0xa5_u8, 0xa4_u8),
        (Control::Inst, 8, 4, 0xbb, 0xba),
        (Control::DirectMonitor, 7, 3, 0x01, 0x00),
    ] {
        for (on, expected_reg) in [(true, after_on), (false, after_off)] {
            let seq_before = state.sequence;
            let cmd = ControlCmd::new(control, on);
            let applied = state.call(IOC_SET_CONTROL, true, cmd.as_bytes()).unwrap();
            assert!(matches!(applied, IoctlReply::ControlApplied));
            assert_eq!(applied.output_bytes(), []);
            assert_eq!(state.sequence, seq_before + expected_seqs);
            assert_eq!(state.backend.regs[reg], expected_reg);
        }
    }

    let tuning = StreamTuning::new(2, 5).unwrap();
    let tuned = state
        .call(IOC_SET_STREAM_TUNING, true, tuning.as_bytes())
        .unwrap();
    assert!(matches!(tuned, IoctlReply::TuningApplied));
    assert_eq!(tuned.output_bytes(), []);
    assert_eq!(state.packing, UrbPacking::Two);

    let reset = state.call(IOC_RESET_TELEMETRY, true, &[]).unwrap();
    assert!(matches!(reset, IoctlReply::TelemetryReset(_)));
    assert_eq!(reset.output_bytes(), []);
    assert_eq!((state.generation, state.epoch), (2, 1));
    let reset2 = state.call(IOC_RESET_TELEMETRY, true, &[]).unwrap();
    assert!(matches!(
        reset2,
        IoctlReply::TelemetryReset(PublicationSequence {
            writing: 3,
            stable: 4,
            epoch: 2
        })
    ));
    assert_eq!((state.generation, state.epoch), (4, 2));
}

fn check_precondition_rejections(state: &mut State<'_, '_>) {
    let valid_ctl = ControlCmd::new(Control::Air, true);
    let valid_tune = StreamTuning::new(1, 4).unwrap();

    for bad_cmd in [0x0000_BC06, 0x803F_BC01, 0x4040_BC01, 0] {
        assert_rejects_clean(state, bad_cmd, true, &[], IoctlError::UnknownCommand, -25);
    }
    for (cmd, bad_in) in [
        (IOC_GET_INFO, &[0_u8][..]),
        (IOC_GET_CONTROLS, &[1]),
        (IOC_RESET_TELEMETRY, &[0]),
        (IOC_SET_CONTROL, &[0; 15]),
        (IOC_SET_STREAM_TUNING, &[0; 17]),
    ] {
        assert_rejects_clean(state, cmd, true, bad_in, IoctlError::InvalidInput, -22);
    }
    for (cmd, payload) in [
        (IOC_SET_CONTROL, valid_ctl.as_bytes()),
        (IOC_SET_STREAM_TUNING, valid_tune.as_bytes()),
        (IOC_RESET_TELEMETRY, &[]),
    ] {
        assert_rejects_clean(
            state,
            cmd,
            false,
            payload,
            IoctlError::PermissionDenied,
            -13,
        );
    }
    let msd_attempt = [4_u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let bad_value = [1_u8, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let bad_reserved = [1_u8, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
    for payload in [msd_attempt, bad_value, bad_reserved] {
        assert_rejects_clean(
            state,
            IOC_SET_CONTROL,
            true,
            &payload,
            IoctlError::InvalidInput,
            -22,
        );
    }
    let bad_pack = [3_u8, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let bad_depth = [2_u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    for payload in [bad_pack, bad_depth] {
        assert_rejects_clean(
            state,
            IOC_SET_STREAM_TUNING,
            true,
            &payload,
            IoctlError::InvalidInput,
            -22,
        );
    }

    for (control, cap_bit) in [
        (Control::Air, CAP_MIC_AIR),
        (Control::Inst, CAP_INST_HIZ),
        (Control::DirectMonitor, CAP_DIRECT_MONITOR),
    ] {
        state.caps = DeviceCaps(!cap_bit);
        let cmd = ControlCmd::new(control, true);
        assert_rejects_clean(
            state,
            IOC_SET_CONTROL,
            true,
            cmd.as_bytes(),
            IoctlError::Unsupported,
            -95,
        );
    }
    state.caps = ALL_SOLO_CAPS;

    for (ids, hs) in [
        ((0x1234, 0x8211), true),
        ((0x1235, 0x8210), true),
        ((0x1235, 0x8211), false),
    ] {
        state.usb_ids = ids;
        state.high_speed = hs;
        assert_rejects_clean(
            state,
            IOC_GET_INFO,
            false,
            &[],
            IoctlError::Unsupported,
            -95,
        );
    }
    state.usb_ids = (0x1235, 0x8211);
    state.high_speed = true;
}

fn check_lifecycle_rejections() {
    for cmd in [
        IOC_GET_INFO,
        IOC_GET_CONTROLS,
        IOC_SET_CONTROL,
        IOC_SET_STREAM_TUNING,
        IOC_RESET_TELEMETRY,
    ] {
        let input = match cmd {
            IOC_SET_CONTROL | IOC_SET_STREAM_TUNING => &[0_u8; 16][..],
            _ => &[],
        };
        let err = dispatch_ioctl::<FakeBackend>(cmd, true, input, None)
            .err()
            .unwrap();
        assert_eq!(err, IoctlError::Disconnected);
        assert_eq!(err.into_negative_errno(|e| e), -19);
    }

    let valid_ctl = ControlCmd::new(Control::Air, true);
    let valid_tune = StreamTuning::new(1, 4).unwrap();
    let bad_ctl = [4_u8; 16];
    let mut backend = FakeBackend::new();

    for phase in [Phase::Detached, Phase::Disconnecting] {
        let (mut rx_id, mut tx_id) = (StreamIdentity::default(), StreamIdentity::default());
        let rx = owner_in(&mut rx_id, phase);
        let tx = owner_in(&mut tx_id, Phase::Idle);
        let mut s = State::new(rx, tx, &mut backend);
        assert_rejects_clean(
            &mut s,
            IOC_SET_CONTROL,
            true,
            &bad_ctl,
            IoctlError::Disconnected,
            -19,
        );
        assert_rejects_clean(
            &mut s,
            IOC_GET_INFO,
            false,
            &[],
            IoctlError::Disconnected,
            -19,
        );
    }

    for (phase, expected, errno) in [
        (Phase::Faulted, IoctlError::Faulted, -5),
        (Phase::Probing, IoctlError::Busy, -16),
        (Phase::Suspending, IoctlError::Busy, -16),
        (Phase::Suspended, IoctlError::Busy, -16),
    ] {
        let (mut rx_id, mut tx_id) = (StreamIdentity::default(), StreamIdentity::default());
        let rx = owner_in(&mut rx_id, Phase::Idle);
        let tx = owner_in(&mut tx_id, phase);
        let mut s = State::new(rx, tx, &mut backend);
        for (cmd, input) in [
            (IOC_GET_INFO, &[][..]),
            (IOC_GET_CONTROLS, &[]),
            (IOC_SET_CONTROL, valid_ctl.as_bytes()),
            (IOC_SET_STREAM_TUNING, valid_tune.as_bytes()),
            (IOC_RESET_TELEMETRY, &[]),
        ] {
            assert_rejects_clean(&mut s, cmd, true, input, expected, errno);
        }
        assert_rejects_clean(
            &mut s,
            IOC_SET_CONTROL,
            true,
            &bad_ctl,
            IoctlError::InvalidInput,
            -22,
        );
    }

    for phase in [Phase::Prepared, Phase::Running] {
        let (mut rx_id, mut tx_id) = (StreamIdentity::default(), StreamIdentity::default());
        let rx = owner_in(&mut rx_id, phase);
        let tx = owner_in(&mut tx_id, Phase::Idle);
        let mut s = State::new(rx, tx, &mut backend);
        assert_rejects_clean(
            &mut s,
            IOC_SET_STREAM_TUNING,
            true,
            valid_tune.as_bytes(),
            IoctlError::Busy,
            -16,
        );
    }
}

#[test]
fn dispatch_routes_all_five_v1_ioctls_and_enforces_rejections() {
    let mut backend = FakeBackend::new();
    let (mut rx_id, mut tx_id) = (StreamIdentity::default(), StreamIdentity::default());
    let rx = owner_in(&mut rx_id, Phase::Idle);
    let tx = owner_in(&mut tx_id, Phase::Idle);
    let mut state = State::new(rx, tx, &mut backend);

    check_happy_paths(&mut state);
    check_precondition_rejections(&mut state);

    // Verify tuned depth 5 is enforced on both stream owners after Prepare + Start.
    for owner in [&mut state.capture, &mut state.playback] {
        assert!(owner.apply(Event::Prepare));
        assert!(owner.apply(Event::Start));
        for slot in 0..5 {
            assert!(owner.reserve(slot).is_some());
        }
        assert!(owner.reserve(5).is_none());
    }
    check_lifecycle_rejections();
}

fn check_protocol_and_overflow_errors(state: &mut State<'_, '_>) {
    let cmd_air = ControlCmd::new(Control::Air, true);

    // Readback mismatch -> EREMOTEIO (-121)
    state.backend.ignore_write = true;
    let err = state
        .call(
            IOC_SET_CONTROL,
            true,
            ControlCmd::new(Control::Inst, true).as_bytes(),
        )
        .err()
        .unwrap();
    assert_eq!(err, IoctlError::ReadbackMismatch);
    assert_eq!(err.code_errno(), Some(-121));
    assert_eq!(err.into_negative_errno(|e| e), -121);
    state.backend.ignore_write = false;

    // Noncanonical Direct Monitor readback or stale sequence -> EPROTO (-71)
    state.backend.noncanonical_readback = Some((7, 2));
    let err = state
        .call(
            IOC_SET_CONTROL,
            true,
            ControlCmd::new(Control::DirectMonitor, true).as_bytes(),
        )
        .err()
        .unwrap();
    assert_eq!(err, IoctlError::Protocol);
    assert_eq!(err.code_errno(), Some(-71));
    state.backend.noncanonical_readback = None;

    state.backend.stale_readback = true;
    let err = state
        .call(IOC_SET_CONTROL, true, cmd_air.as_bytes())
        .err()
        .unwrap();
    assert_eq!(err, IoctlError::Protocol);
    state.backend.stale_readback = false;

    // Generation/epoch exhaustion or odd generation -> EOVERFLOW (-75)
    for (generation, epoch) in [(1, 0), (u64::MAX - 3, 0), (0, u64::MAX)] {
        state.generation = generation;
        state.epoch = epoch;
        assert_rejects_clean(
            state,
            IOC_RESET_TELEMETRY,
            true,
            &[],
            IoctlError::Overflow,
            -75,
        );
    }
}

struct OnlyConfirm(bool);

impl EasyStartBackend for OnlyConfirm {
    type Error = ();

    fn capabilities(&self) -> Option<DeviceCaps> {
        Some(ALL_SOLO_CAPS)
    }

    fn read_enabled(&mut self) -> Option<bool> {
        Some(self.0)
    }

    fn disable_persistently(&mut self) -> Result<(), ()> {
        self.0 = false;
        Ok(())
    }
}

#[test]
fn dispatch_maps_readback_overflow_transport_errors_and_sequence_wrap() {
    let mut backend = FakeBackend::new();
    let (mut rx_id, mut tx_id) = (StreamIdentity::default(), StreamIdentity::default());
    let rx = owner_in(&mut rx_id, Phase::Idle);
    let tx = owner_in(&mut tx_id, Phase::Idle);
    let mut state = State::new(rx, tx, &mut backend);
    state.sequence = 0xfffe;

    let cmd_air = ControlCmd::new(Control::Air, true);
    assert!(matches!(
        state.call(IOC_SET_CONTROL, true, cmd_air.as_bytes()),
        Ok(IoctlReply::ControlApplied)
    ));
    assert_eq!(state.sequence, 2);

    state.sequence = 0xffff;
    assert!(matches!(
        state.call(IOC_GET_CONTROLS, false, &[]),
        Ok(IoctlReply::Controls(_))
    ));
    assert_eq!(state.sequence, 3);

    check_protocol_and_overflow_errors(&mut state);

    // Backend reset failure leaves (generation, epoch) unchanged
    state.generation = 4;
    state.epoch = 2;
    state.backend.reset_err = Some(-5);
    let err = state.call(IOC_RESET_TELEMETRY, true, &[]).err().unwrap();
    assert_eq!(err, IoctlError::Transport(-5));
    assert_eq!(err.code_errno(), None);
    assert_eq!(err.into_negative_errno(|e| e), -5);
    assert_eq!((state.generation, state.epoch), (4, 2));
    state.backend.reset_err = None;

    // Clock, get_controls, and set_control transport error propagation
    state.backend.clock_err = Some(-110);
    assert_eq!(
        state.call(IOC_GET_INFO, false, &[]).err(),
        Some(IoctlError::Transport(-110))
    );
    state.backend.clock_err = None;

    state.backend.ack_err = Some(-71);
    assert_eq!(
        state.call(IOC_GET_CONTROLS, false, &[]).err(),
        Some(IoctlError::Transport(-71))
    );
    state.backend.ack_err = None;

    state.backend.recv_err = Some(-19);
    assert_eq!(
        state.call(IOC_SET_CONTROL, true, cmd_air.as_bytes()).err(),
        Some(IoctlError::Transport(-19))
    );
    state.backend.recv_err = None;

    // Check remaining code_errno mappings explicitly
    let mappings: [(IoctlError<i32>, Option<i32>, i32); 11] = [
        (IoctlError::UnknownCommand, Some(-25), -25),
        (IoctlError::InvalidInput, Some(-22), -22),
        (IoctlError::PermissionDenied, Some(-13), -13),
        (IoctlError::Disconnected, Some(-19), -19),
        (IoctlError::Busy, Some(-16), -16),
        (IoctlError::Faulted, Some(-5), -5),
        (IoctlError::Unsupported, Some(-95), -95),
        (IoctlError::ReadbackMismatch, Some(-121), -121),
        (IoctlError::Protocol, Some(-71), -71),
        (IoctlError::Overflow, Some(-75), -75),
        (IoctlError::Transport(-42), None, -42),
    ];
    for (err, code, neg) in mappings {
        assert_eq!(err.code_errno(), code);
        assert_eq!(err.into_negative_errno(|e| e), neg);
    }

    // Persistent MSD confirmation remains separate from all /dev/scarlett0 ioctls.
    let mut msd = OnlyConfirm(true);
    assert_eq!(
        audio_core::easy_start::handle(Action::ConfirmDisable, &mut msd),
        Ok(EasyStartOutcome::Observed { enabled: false })
    );
}

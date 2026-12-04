use audio_core::switch_change::{Outcome, PackedSwitch, PackedSwitchChange};
use audio_core::vendor_exchange::Transport;
use audio_proto::{CAP_INST_HIZ, CAP_MIC_AIR, DeviceCaps};

fn change(switch: PackedSwitch, enabled: bool) -> PackedSwitchChange {
    PackedSwitchChange {
        switch,
        enabled,
        prior_sequence: 0xfffe,
        upload_sequence: 0xffff,
        activation_sequence: 0,
        readback_sequence: 1,
    }
}

struct Recorder {
    calls: usize,
    fail_at: Option<usize>,
    sent: [usize; 4],
    replies: [Vec<u8>; 4],
    frames: Vec<Vec<u8>>,
}

impl Recorder {
    fn new(before: u8, after: u8) -> Self {
        Self {
            calls: 0,
            fail_at: None,
            sent: [24, 25, 20, 24],
            replies: [
                vec![
                    0, 0, 128, 0, 1, 0, 0xfe, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, before,
                ],
                vec![1, 0, 128, 0, 0, 0, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0],
                vec![2, 0, 128, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                vec![0, 0, 128, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, after],
            ],
            frames: Vec::new(),
        }
    }

    fn complete(&mut self, stage: usize) -> Result<usize, usize> {
        let call = self.calls;
        assert!(call < 12);
        assert_eq!(call % 3, stage, "OUT, ACK, IN per command");
        self.calls += 1;
        if self.fail_at == Some(call) {
            Err(call)
        } else {
            Ok(call / 3)
        }
    }
}

impl<const N: usize> Transport<N> for Recorder {
    type Error = usize;

    fn send(&mut self, setup: [u8; 8], frame: &[u8; N]) -> Result<usize, usize> {
        let c = self.complete(0)?;
        assert_eq!(setup, [0x21, 2, 0, 0, 4, 0, [24, 25, 20, 24][c], 0]);
        self.frames.push(frame.to_vec());
        Ok(self.sent[c])
    }

    fn wait_for_ack(&mut self) -> Result<(), usize> {
        self.complete(1).map(|_| ())
    }

    fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], usize> {
        let c = self.complete(2)?;
        assert_eq!(setup, [0xa1, 3, 0, 0, 4, 0, [17, 16, 16, 17][c], 0]);
        Ok(&self.replies[c])
    }
}

#[test]
fn preserves_neighbors_and_reports_only_the_final_read() {
    for (switch, cap, register, code, enabled, before, uploaded, after, observed) in [
        (
            PackedSwitch::Air,
            CAP_MIC_AIR,
            9,
            8,
            true,
            0xa4,
            0xa5,
            0x7e,
            false,
        ),
        (
            PackedSwitch::InputLevel,
            CAP_INST_HIZ,
            8,
            7,
            false,
            0x6b,
            0x6a,
            0x81,
            true,
        ),
        (
            PackedSwitch::Air,
            CAP_MIC_AIR,
            9,
            8,
            false,
            0xff,
            0xfe,
            0x80,
            false,
        ),
    ] {
        let mut io = Recorder::new(before, after);
        assert_eq!(
            change(switch, enabled).apply(DeviceCaps(cap), 4, &mut io),
            Ok(Outcome::Observed(observed)),
            "report the packed bit from post-activation readback"
        );
        assert_eq!(io.calls, 12);
        assert_eq!(
            io.frames,
            [
                vec![
                    0, 0, 128, 0, 8, 0, 0xfe, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, register, 0, 0, 0, 1,
                    0, 0, 0
                ],
                vec![
                    1, 0, 128, 0, 9, 0, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, register, 0, 0, 0, 1,
                    0, 0, 0, uploaded
                ],
                vec![
                    2, 0, 128, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, code, 0, 0, 0
                ],
                vec![
                    0, 0, 128, 0, 8, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, register, 0, 0, 0, 1, 0, 0, 0
                ],
            ]
        );
    }
}

#[test]
fn v1_packed_setters_modify_only_bit_zero_and_report_readback() {
    use audio_core::control_dispatch::{SwitchSequences, apply_control};
    use audio_proto::setter::ControlCmd;

    let sequences = SwitchSequences {
        prior: 0xfffe,
        upload: 0xffff,
        activation: 0,
        readback: 1,
    };
    for (id, cap, register, code, value) in [(1, CAP_MIC_AIR, 9, 8, 1), (2, CAP_INST_HIZ, 8, 7, 0)]
    {
        let mut bytes = [0; 16];
        bytes[0] = id;
        bytes[4] = value;
        let request = ControlCmd::decode(&bytes).unwrap();
        let mut io = Recorder::new(0xea, 1 - value);
        assert_eq!(
            apply_control(request, DeviceCaps(cap), 4, sequences, &mut io),
            Ok(Outcome::Observed(value == 0))
        );
        assert_eq!(io.calls, 12);
        assert_eq!(
            io.frames.iter().map(|frame| frame[16]).collect::<Vec<_>>(),
            [register, register, code, register]
        );
        assert_eq!(io.frames[1][24], 0xea | value);
    }
}

#[test]
fn unsupported_switch_never_reads_or_writes() {
    for (switch, cap) in [
        (PackedSwitch::Air, CAP_MIC_AIR),
        (PackedSwitch::InputLevel, CAP_INST_HIZ),
    ] {
        let mut io = Recorder::new(0xfe, 0xff);
        assert_eq!(
            change(switch, true).apply(DeviceCaps(!cap), 4, &mut io),
            Ok(Outcome::Unsupported)
        );
        assert_eq!(io.calls, 0);
    }
}

#[test]
fn all_transport_errors_stop_without_retry() {
    for call in 0..12 {
        let mut io = Recorder {
            fail_at: Some(call),
            ..Recorder::new(0x54, 0x55)
        };
        assert_eq!(
            change(PackedSwitch::Air, true).apply(DeviceCaps(CAP_MIC_AIR), 4, &mut io),
            Err(call)
        );
        assert_eq!(io.calls, call + 1);
    }
}

#[test]
fn invalid_exchanges_never_authorize_the_next_command() {
    let update = change(PackedSwitch::InputLevel, true);
    for c in 0..4 {
        let mut io = Recorder::new(0x54, 0x55);
        io.sent[c] -= 1;
        assert_eq!(
            update.apply(DeviceCaps(CAP_INST_HIZ), 4, &mut io),
            Ok(Outcome::Unknown)
        );
        assert_eq!(io.calls, 3 * c + 1);
        let mut io = Recorder::new(0x54, 0x55);
        if c == 3 {
            io.replies[3] = io.replies[0].clone();
        } else {
            io.replies[c][6] ^= 1;
        }
        assert_eq!(
            update.apply(DeviceCaps(CAP_INST_HIZ), 4, &mut io),
            Ok(Outcome::Unknown)
        );
        assert_eq!(io.calls, 3 * c + 3);
    }
}

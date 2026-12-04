use audio_core::direct_monitor::{DirectMonitorChange, Outcome};
use audio_core::vendor_exchange::Transport;
use audio_proto::{CAP_DIRECT_MONITOR, DeviceCaps};

const CHANGE: DirectMonitorChange = DirectMonitorChange {
    enabled: true,
    upload_sequence: 0xfffe,
    activation_sequence: 0xffff,
    readback_sequence: 0,
};
const CAPS: DeviceCaps = DeviceCaps(CAP_DIRECT_MONITOR);

struct Recorder {
    calls: usize,
    fail_at: Option<usize>,
    sent: [usize; 3],
    replies: [Vec<u8>; 3],
    enabled: bool,
}

impl Recorder {
    fn new(enabled: bool, observed: u8) -> Self {
        Self {
            calls: 0,
            fail_at: None,
            sent: [25, 20, 24],
            replies: [
                vec![1, 0, 128, 0, 0, 0, 0xfe, 0xff, 0, 0, 0, 0, 0, 0, 0, 0],
                vec![2, 0, 128, 0, 0, 0, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0],
                vec![0, 0, 128, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, observed],
            ],
            enabled,
        }
    }

    fn complete(&mut self, stage: usize) -> Result<usize, usize> {
        let call = self.calls;
        assert!(call < 9);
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
        let command = self.complete(0)?;
        assert_eq!(setup, [0x21, 2, 0, 0, 4, 0, [25, 20, 24][command], 0]);
        let expected: &[u8] = match command {
            0 => &[
                1,
                0,
                128,
                0,
                9,
                0,
                0xfe,
                0xff,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                7,
                0,
                0,
                0,
                1,
                0,
                0,
                0,
                u8::from(self.enabled),
            ],
            1 => &[
                2, 0, 128, 0, 4, 0, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0,
            ],
            2 => &[
                0, 0, 128, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 1, 0, 0, 0,
            ],
            _ => unreachable!(),
        };
        assert_eq!(frame.as_slice(), expected);
        Ok(self.sent[command])
    }

    fn wait_for_ack(&mut self) -> Result<(), usize> {
        self.complete(1).map(|_| ())
    }

    fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], usize> {
        let command = self.complete(2)?;
        assert_eq!(setup, [0xa1, 3, 0, 0, 4, 0, [16, 16, 17][command], 0]);
        Ok(&self.replies[command])
    }
}

#[test]
fn observe_direct_monitor_only_after_upload_activation_and_readback() {
    for (enabled, value, outcome) in [
        (true, 0, Outcome::Observed(false)),
        (false, 1, Outcome::Observed(true)),
        (true, 2, Outcome::Unknown),
    ] {
        let mut io = Recorder::new(enabled, value);
        let change = DirectMonitorChange { enabled, ..CHANGE };
        assert_eq!(
            change.apply(CAPS, 4, &mut io),
            Ok(outcome),
            "report only the independent whole-byte Direct Monitor readback"
        );
        assert_eq!(io.calls, 9);
    }
}

#[test]
fn v1_direct_monitor_setter_returns_the_independent_observation() {
    use audio_core::control_dispatch::{SwitchSequences, apply_control};
    use audio_proto::setter::ControlCmd;

    let request = ControlCmd::decode(&[3, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap();
    let sequences = SwitchSequences {
        prior: 77,
        upload: 0xfffe,
        activation: 0xffff,
        readback: 0,
    };
    for (observed, expected) in [(0, Outcome::Observed(false)), (2, Outcome::Unknown)] {
        let mut io = Recorder::new(true, observed);
        assert_eq!(
            apply_control(request, CAPS, 4, sequences, &mut io),
            Ok(expected)
        );
        assert_eq!(io.calls, 9);
    }
}

#[test]
fn unsupported_mask_causes_no_transfer() {
    let mut io = Recorder::new(true, 1);
    assert_eq!(
        CHANGE.apply(DeviceCaps(!CAP_DIRECT_MONITOR), 4, &mut io),
        Ok(Outcome::Unsupported)
    );
    assert_eq!(io.calls, 0);
}

#[test]
fn stop_on_the_first_transport_error() {
    for call in 0..9 {
        let mut io = Recorder {
            fail_at: Some(call),
            ..Recorder::new(true, 1)
        };
        assert_eq!(CHANGE.apply(CAPS, 4, &mut io), Err(call));
        assert_eq!(io.calls, call + 1);
    }
}

#[test]
fn stop_on_an_incomplete_out_or_mismatched_framed_reply() {
    for command in 0..3 {
        let mut io = Recorder::new(true, 1);
        io.sent[command] -= 1;
        assert_eq!(CHANGE.apply(CAPS, 4, &mut io), Ok(Outcome::Unknown));
        assert_eq!(io.calls, command * 3 + 1);

        let mut io = Recorder::new(true, 1);
        io.replies[command][6] ^= 1;
        assert_eq!(CHANGE.apply(CAPS, 4, &mut io), Ok(Outcome::Unknown));
        assert_eq!(io.calls, command * 3 + 3);
    }
}

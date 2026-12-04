use audio_core::control_dispatch::{SwitchSequences, apply_control};
use audio_core::switch_change::Outcome;
use audio_core::vendor_exchange::Transport;
use audio_proto::{DeviceCaps, setter::ControlCmd};

const SEQUENCES: SwitchSequences = SwitchSequences {
    prior: 0xfffe,
    upload: 0xffff,
    activation: 0,
    readback: 1,
};

struct FailFirst {
    commands: Vec<(u8, u8, u16, usize)>,
}

impl<const N: usize> Transport<N> for FailFirst {
    type Error = u8;

    fn send(&mut self, setup: [u8; 8], frame: &[u8; N]) -> Result<usize, u8> {
        assert_eq!(setup[4], 4);
        self.commands.push((
            frame[0],
            frame[16],
            u16::from_le_bytes([frame[6], frame[7]]),
            N,
        ));
        Err(91)
    }

    fn wait_for_ack(&mut self) -> Result<(), u8> {
        panic!("no ACK after failed or unsupported send")
    }

    fn receive(&mut self, _: [u8; 8]) -> Result<&[u8], u8> {
        panic!("no IN after failed or unsupported send")
    }
}

#[test]
fn ordinary_control_requires_its_own_capability_before_any_transfer() {
    for (id, cap, first) in [
        (1, 1_u64, (0, 9, SEQUENCES.prior, 24)),
        (2, 2, (0, 8, SEQUENCES.prior, 24)),
        (3, 4, (1, 7, SEQUENCES.upload, 25)),
    ] {
        let mut bytes = [0; 16];
        bytes[0] = id;
        bytes[4] = 1;
        let request = ControlCmd::decode(&bytes).unwrap();
        let mut io = FailFirst { commands: vec![] };
        assert_eq!(
            apply_control(request, DeviceCaps(!cap), 4, SEQUENCES, &mut io),
            Ok(Outcome::Unsupported),
            "an ordinary setter must refuse without the selected switch capability"
        );
        assert_eq!(io.commands.as_slice(), &[]);
        assert_eq!(
            apply_control(request, DeviceCaps(cap), 4, SEQUENCES, &mut io),
            Err(91)
        );
        assert_eq!(io.commands, [first]);
    }
}

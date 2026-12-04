use audio_core::control_dispatch::get_controls;
use audio_core::vendor_exchange::Transport;
use audio_proto::{DeviceCaps, control_state::ControlState};

#[derive(Default)]
struct Recorder {
    commands: Vec<(u8, u16)>,
    calls: usize,
    fail_at: Option<usize>,
    values: [u8; 4],
    reply: [u8; 17],
}

impl Recorder {
    fn stage(&mut self, stage: usize) -> Result<(), i32> {
        assert_eq!(self.calls % 3, stage);
        self.calls += 1;
        if self.fail_at == Some(self.calls) {
            Err(-19)
        } else {
            Ok(())
        }
    }

    fn query(&mut self, mask: u64) -> Result<ControlState, i32> {
        let mut next = 0xfffe_u16;
        let reply = get_controls(
            DeviceCaps(mask),
            4,
            || {
                let seq = next;
                next = next.wrapping_add(1);
                seq
            },
            self,
        );
        assert_eq!(self.commands.len(), usize::from(next.wrapping_sub(0xfffe)));
        reply
    }
}

impl Transport for Recorder {
    type Error = i32;

    fn send(&mut self, setup: [u8; 8], frame: &[u8; 24]) -> Result<usize, i32> {
        assert_eq!(setup, [0x21, 2, 0, 0, 4, 0, 24, 0]);
        let [lo, hi] = [frame[6], frame[7]];
        let reg = frame[16];
        assert_eq!(
            frame,
            &[
                0, 0, 128, 0, 8, 0, lo, hi, 0, 0, 0, 0, 0, 0, 0, 0, reg, 0, 0, 0, 1, 0, 0, 0
            ]
        );
        let index = [9, 8, 7, 4].iter().position(|&x| x == reg).unwrap();
        self.commands.push((reg, u16::from_le_bytes([lo, hi])));
        self.stage(0)?;
        self.reply = [
            0,
            0,
            128,
            0,
            1,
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
            self.values[index],
        ];
        Ok(24)
    }

    fn wait_for_ack(&mut self) -> Result<(), i32> {
        self.stage(1)
    }

    fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], i32> {
        self.stage(2)?;
        assert_eq!(setup, [0xa1, 3, 0, 0, 4, 0, 17, 0]);
        Ok(&self.reply)
    }
}

#[test]
fn read_only_query_skips_absent_controls_and_inverts_only_observed_msd() {
    for (mask, values, verified, on, regs) in [
        (15_u64, [0xfe, 0xff, 2, 0], 11, 10, &[9, 8, 7, 4][..]),
        (!2, [1, 1, 1, 1], 13, 5, &[9, 7, 4][..]),
        (8, [0, 0, 0, 2], 0, 0, &[4][..]),
        (!15, [1, 1, 1, 0], 0, 0, &[][..]),
    ] {
        let mut io = Recorder {
            values,
            ..Recorder::default()
        };
        let wire = io.query(mask).unwrap();
        assert_eq!(
            &wire.as_bytes()[16..24],
            &[verified, 0, 0, 0, on, 0, 0, 0],
            "only verified switch reads may set the v1 masks"
        );
        let expected: Vec<_> = regs.iter().copied().zip([0xfffe, 0xffff, 0, 1]).collect();
        assert_eq!(io.commands, expected);
        assert_eq!(io.calls, 3 * regs.len());
    }
}

#[test]
fn the_first_transport_error_aborts_the_whole_get_without_another_command() {
    for call in 1..=12 {
        let mut io = Recorder {
            fail_at: Some(call),
            ..Recorder::default()
        };
        assert_eq!(
            io.query(15).err(),
            Some(-19),
            "GET_CONTROLS must return the actual transport error"
        );
        assert_eq!(io.calls, call);
    }
}

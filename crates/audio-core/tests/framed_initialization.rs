use audio_core::vendor_exchange::{Transport, read_firmware_version};

struct Recorder {
    calls: usize,
    fail_at: Option<usize>,
    sent: [usize; 2],
    replies: [Vec<u8>; 2],
}

impl Recorder {
    fn new() -> Self {
        let mut firmware = vec![0; 100];
        firmware[..8].copy_from_slice(&[2, 0, 0, 0, 84, 0, 1, 0]);
        firmware[24..28].copy_from_slice(&[0x78, 0x56, 0x34, 0x12]);
        Self {
            calls: 0,
            fail_at: None,
            sent: [16; 2],
            replies: [vec![0; 16], firmware],
        }
    }

    fn complete(&mut self, stage: usize) -> Result<usize, usize> {
        let call = self.calls;
        assert!(call < 6, "no retry or third command");
        assert_eq!(call % 3, stage, "OUT, ACK, IN in each exchange");
        self.calls += 1;
        if self.fail_at == Some(call) {
            Err(call)
        } else {
            Ok(call / 3)
        }
    }
}

impl Transport<16> for Recorder {
    type Error = usize;

    fn send(&mut self, setup: [u8; 8], frame: &[u8; 16]) -> Result<usize, usize> {
        assert_eq!(setup, [0x21, 2, 0, 0, 4, 0, 16, 0]);
        let cmd = if self.calls == 0 { 0 } else { 2 };
        assert_eq!(*frame, [cmd, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let command = self.complete(0)?;
        Ok(self.sent[command])
    }

    fn wait_for_ack(&mut self) -> Result<(), usize> {
        self.complete(1).map(|_| ())
    }

    fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], usize> {
        let length = if self.calls == 2 { 16 } else { 100 };
        assert_eq!(setup, [0xa1, 3, 0, 0, 4, 0, length, 0]);
        let command = self.complete(2)?;
        Ok(&self.replies[command])
    }
}

#[test]
fn firmware_requires_two_distinct_matched_init_replies() {
    for (first_seq, second_seq) in [(0, 1), (1, 0)] {
        let mut io = Recorder::new();
        io.replies[0][6] = first_seq;
        io.replies[1][6] = second_seq;
        assert_eq!(
            read_firmware_version(4, &mut io),
            Ok(Some(0x1234_5678)),
            "firmware comes from INIT_2 after a matched INIT_1"
        );
        assert_eq!(io.calls, 6);
    }
}

#[test]
fn transport_errors_stop_at_the_failing_call() {
    for call in 0..6 {
        let mut io = Recorder {
            fail_at: Some(call),
            ..Recorder::new()
        };
        assert_eq!(read_firmware_version(4, &mut io), Err(call));
        assert_eq!(io.calls, call + 1);
    }
}

#[test]
fn bad_lengths_or_replies_do_not_advance_the_exchange() {
    for command in 0..2 {
        for length in [15, 17] {
            let mut io = Recorder::new();
            io.sent[command] = length;
            assert_eq!(read_firmware_version(4, &mut io), Ok(None));
            assert_eq!(io.calls, command * 3 + 1);
        }
        for invalid in [vec![0; 15], vec![0; 17], vec![0; 100], vec![0xff; 16]] {
            let mut io = Recorder::new();
            io.replies[command] = invalid;
            assert_eq!(read_firmware_version(4, &mut io), Ok(None));
            assert_eq!(io.calls, command * 3 + 3);
        }
    }
}

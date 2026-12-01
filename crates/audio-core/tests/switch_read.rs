use audio_core::solo_control::{ConfigItem, ConfigRead};
use audio_core::switch_read::Transport;

#[derive(Debug, Eq, PartialEq)]
enum Call {
    Send([u8; 8], [u8; 24]),
    Wait,
    Receive([u8; 8]),
}

struct Recorder {
    sent: Result<usize, i32>,
    ack: Result<(), i32>,
    reply: Result<Vec<u8>, i32>,
    calls: Vec<Call>,
}

impl Recorder {
    fn air() -> Self {
        Self {
            sent: Ok(24),
            ack: Ok(()),
            reply: Ok(vec![
                0, 0, 128, 0, 1, 0, 0x34, 0x12, 0, 0, 0, 0, 0, 0, 0, 0, 0xfe,
            ]),
            calls: Vec::new(),
        }
    }
}

impl Transport for Recorder {
    type Error = i32;

    fn send(&mut self, setup: [u8; 8], frame: &[u8; 24]) -> Result<usize, i32> {
        self.calls.push(Call::Send(setup, *frame));
        self.sent
    }

    fn wait_for_ack(&mut self) -> Result<(), i32> {
        self.calls.push(Call::Wait);
        self.ack
    }

    fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], i32> {
        self.calls.push(Call::Receive(setup));
        self.reply.as_deref().map_err(|error| *error)
    }
}

const READ: ConfigRead = ConfigRead {
    item: ConfigItem::Air,
    sequence: 0x1234,
};

fn exchange() -> [Call; 3] {
    [
        Call::Send(
            [0x21, 2, 0, 0, 4, 0, 24, 0],
            [
                0, 0, 128, 0, 8, 0, 0x34, 0x12, 0, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 1, 0, 0, 0,
            ],
        ),
        Call::Wait,
        Call::Receive([0xa1, 3, 0, 0, 4, 0, 17, 0]),
    ]
}

#[test]
fn observes_only_the_matching_reply_after_out_and_ack() {
    let mut transport = Recorder::air();
    assert_eq!(
        READ.read_switch(4, &mut transport),
        Ok(Some(false)),
        "read the packed Air bit from the independent reply"
    );
    assert_eq!(transport.calls, exchange());

    for (index, replacement) in [(0, 1), (6, 0), (12, 1)] {
        let mut transport = Recorder::air();
        transport.reply.as_mut().unwrap()[index] = replacement;
        assert_eq!(READ.read_switch(4, &mut transport), Ok(None));
        assert_eq!(transport.calls, exchange());
    }
}

#[test]
fn aborts_on_the_first_failed_or_incomplete_stage() {
    for (sent, ack, reply_error, expected, calls) in [
        (Err(-5), Ok(()), None, Err(-5), 1),
        (Ok(23), Ok(()), None, Ok(None), 1),
        (Ok(25), Ok(()), None, Ok(None), 1),
        (Ok(24), Err(-110), None, Err(-110), 2),
        (Ok(24), Ok(()), Some(-19), Err(-19), 3),
    ] {
        let mut transport = Recorder {
            sent,
            ack,
            ..Recorder::air()
        };
        if let Some(error) = reply_error {
            transport.reply = Err(error);
        }
        assert_eq!(READ.read_switch(4, &mut transport), expected);
        assert_eq!(transport.calls, exchange()[..calls]);
    }
}

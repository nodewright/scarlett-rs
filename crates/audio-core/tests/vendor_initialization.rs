use audio_core::solo_vendor_interface;
use audio_core::vendor_exchange::{
    InitializationTransport, Transport, initialize_vendor_interface,
};

#[derive(Debug, Eq, PartialEq)]
enum Call {
    Initial([u8; 8]),
    AckOnly(u8),
    Send(u8),
    Wait,
    Receive(u8),
}

struct Recorder {
    calls: Vec<Call>,
    initial: Result<usize, u8>,
    ready: Result<(), u8>,
    firmware: [u8; 100],
    in_error: Option<u8>,
}

impl Recorder {
    fn new() -> Self {
        let mut firmware = [0; 100];
        firmware[..8].copy_from_slice(&[2, 0, 0, 0, 84, 0, 1, 0]);
        firmware[24..28].copy_from_slice(&0x7654_3210u32.to_le_bytes());
        Self {
            calls: Vec::new(),
            initial: Ok(24),
            ready: Ok(()),
            firmware,
            in_error: None,
        }
    }
}

impl InitializationTransport for Recorder {
    fn read_initial(&mut self, setup: [u8; 8]) -> Result<usize, u8> {
        self.calls.push(Call::Initial(setup));
        self.initial
    }

    fn start_ack_only(&mut self, interface: u8) -> Result<(), u8> {
        self.calls.push(Call::AckOnly(interface));
        self.ready
    }
}

impl Transport<16> for Recorder {
    type Error = u8;

    fn send(&mut self, setup: [u8; 8], frame: &[u8; 16]) -> Result<usize, u8> {
        assert_eq!(setup, [0x21, 2, 0, 0, 3, 0, 16, 0]);
        self.calls.push(Call::Send(frame[0]));
        Ok(frame.len())
    }

    fn wait_for_ack(&mut self) -> Result<(), u8> {
        self.calls.push(Call::Wait);
        Ok(())
    }

    fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], u8> {
        self.calls.push(Call::Receive(setup[6]));
        if let Some(error) = self.in_error {
            return Err(error);
        }
        match setup {
            [0xa1, 3, 0, 0, 3, 0, 16, 0] => Ok(&[0; 16]),
            [0xa1, 3, 0, 0, 3, 0, 100, 0] => Ok(&self.firmware),
            _ => panic!("unexpected framed IN setup"),
        }
    }
}

#[test]
fn firmware_requires_unframed_read_and_ack_only_startup() {
    let fixture = include_bytes!("fixtures/solo-0645-config.bin");
    let interface = solo_vendor_interface(fixture).unwrap();
    for length in [0, 1, 23, 24] {
        let mut io = Recorder {
            initial: Ok(length),
            ..Recorder::new()
        };
        assert_eq!(
            initialize_vendor_interface(interface, &mut io),
            Ok(Some(0x7654_3210)),
            "firmware follows the unframed read and ACK-only startup"
        );
        assert_eq!(
            io.calls,
            [
                Call::Initial([0xa1, 0, 0, 0, 3, 0, 24, 0]),
                Call::AckOnly(3),
                Call::Send(0),
                Call::Wait,
                Call::Receive(16),
                Call::Send(2),
                Call::Wait,
                Call::Receive(100),
            ]
        );
    }
}

#[test]
fn failed_startup_never_sends_a_framed_command() {
    for (initial, ready, result, calls) in [
        (Err(19), Err(23), Err(19), 1),
        (Ok(25), Ok(()), Ok(None), 1),
        (Ok(usize::MAX), Err(23), Ok(None), 1),
        (Ok(7), Err(23), Err(23), 2),
    ] {
        let mut io = Recorder {
            initial,
            ready,
            ..Recorder::new()
        };
        assert_eq!(initialize_vendor_interface(4, &mut io), result);
        assert_eq!(
            io.calls,
            [
                Call::Initial([0xa1, 0, 0, 0, 4, 0, 24, 0]),
                Call::AckOnly(4)
            ][..calls]
        );
    }
}

#[test]
fn successful_startup_still_requires_matching_framed_replies() {
    let mut io = Recorder {
        in_error: Some(31),
        ..Recorder::new()
    };
    assert_eq!(initialize_vendor_interface(3, &mut io), Err(31));
    assert_eq!(io.calls.len(), 5);
    let mut io = Recorder::new();
    io.firmware[6] = 2;
    assert_eq!(initialize_vendor_interface(3, &mut io), Ok(None));
    assert_eq!(io.calls.len(), 8);
}

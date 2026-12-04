use audio_core::probe_claims::ProbeInterfaces;
use audio_core::probe_startup::{InitializedSolo, claim_and_initialize_solo};
use audio_core::vendor_exchange::{InitializationTransport, ProbeTransport, Transport};

const SOLO: &[u8; 271] = include_bytes!("fixtures/solo-0645-config.bin");

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Call {
    Claim(u8),
    Initial(u8),
    Start(u8),
    Send(u8),
    Wait,
    Receive(u8),
    Join,
    Release(u16),
}

struct Bus {
    calls: Vec<Call>,
    fail_at: Option<usize>,
    receiver_live: bool,
    initial_len: usize,
    reply: [u8; 100],
}

impl Bus {
    fn new() -> Self {
        let mut reply = [0; 100];
        reply[..8].copy_from_slice(&[2, 0, 0, 0, 84, 0, 1, 0]);
        Self {
            calls: Vec::new(),
            fail_at: None,
            receiver_live: false,
            initial_len: 24,
            reply,
        }
    }

    fn record(&mut self, call: Call) -> Result<(), usize> {
        let index = self.calls.len();
        self.calls.push(call);
        if self.fail_at == Some(index) {
            Err(index + 41)
        } else {
            Ok(())
        }
    }

    fn probe(&mut self, bytes: &[u8]) -> Result<Option<InitializedSolo<u16>>, usize> {
        claim_and_initialize_solo((0x1235, 0x8211), true, (0, 0), bytes, self)
    }
}

impl ProbeInterfaces for Bus {
    type Claim = u16;
    type Error = usize;

    fn claim(&mut self, number: u8) -> Result<u16, usize> {
        self.record(Call::Claim(number))?;
        Ok(500 + u16::from(number))
    }

    fn release(&mut self, receipt: u16) {
        assert!(
            !self.receiver_live,
            "receiver must be joined before release"
        );
        self.calls.push(Call::Release(receipt));
    }
}

impl InitializationTransport for Bus {
    fn read_initial(&mut self, setup: [u8; 8]) -> Result<usize, usize> {
        self.record(Call::Initial(setup[4]))?;
        Ok(self.initial_len)
    }

    fn start_ack_only(&mut self, interface: u8) -> Result<(), usize> {
        self.receiver_live = true; // Includes partial startup on error.
        self.record(Call::Start(interface))
    }
}

impl ProbeTransport for Bus {
    fn stop_ack_and_join(&mut self) {
        assert!(self.receiver_live);
        self.calls.push(Call::Join);
        self.receiver_live = false;
    }
}

impl Transport<16> for Bus {
    type Error = usize;

    fn send(&mut self, _: [u8; 8], frame: &[u8; 16]) -> Result<usize, usize> {
        self.record(Call::Send(frame[0]))?;
        Ok(16)
    }

    fn wait_for_ack(&mut self) -> Result<(), usize> {
        self.record(Call::Wait)
    }

    fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], usize> {
        self.record(Call::Receive(setup[6]))?;
        if setup[6] == 16 {
            Ok(&[0; 16])
        } else {
            Ok(&self.reply)
        }
    }
}

fn startup(vendor: u8) -> [Call; 11] {
    [
        Call::Claim(1),
        Call::Claim(2),
        Call::Claim(vendor),
        Call::Initial(vendor),
        Call::Start(vendor),
        Call::Send(0),
        Call::Wait,
        Call::Receive(16),
        Call::Send(2),
        Call::Wait,
        Call::Receive(100),
    ]
}

#[test]
fn each_backend_error_unwinds_only_acquired_resources_in_order() {
    let sequence = startup(3);
    for failed in 0..sequence.len() {
        let mut bus = Bus {
            fail_at: Some(failed),
            ..Bus::new()
        };
        assert_eq!(bus.probe(SOLO).unwrap_err(), failed + 41);
        let mut expected = sequence[..=failed].to_vec();
        if failed >= 4 {
            expected.push(Call::Join);
        }
        let receipts = [501, 502, 503];
        expected.extend(
            receipts[..failed.min(3)]
                .iter()
                .rev()
                .copied()
                .map(Call::Release),
        );
        assert_eq!(
            bus.calls, expected,
            "claim and initialization rollback at stage {failed}"
        );
        assert!(!bus.receiver_live);
    }
}

#[test]
fn invalid_startup_response_releases_all_claims_without_publishing() {
    let sequence = startup(3);
    for invalid_firmware in [false, true] {
        let mut bus = Bus::new();
        let mut expected = if invalid_firmware {
            bus.reply[6] = 2;
            let mut calls = sequence.to_vec();
            calls.push(Call::Join);
            calls
        } else {
            bus.initial_len = 25;
            sequence[..4].to_vec()
        };
        assert!(bus.probe(SOLO).unwrap().is_none());
        expected.extend([Call::Release(503), Call::Release(502), Call::Release(501)]);
        assert_eq!(
            bus.calls, expected,
            "invalid response must return all claims"
        );
        assert!(!bus.receiver_live);
    }
}

#[test]
fn successful_startup_hands_off_verified_firmware_and_the_actual_siblings() {
    let mut moved = SOLO.to_vec();
    moved[257] = 4;
    moved[4] = 5;
    moved.splice(255..255, [9, 4, 3, 0, 0, 0xfe, 0, 0, 0]);
    let length = u16::try_from(moved.len()).unwrap().to_le_bytes();
    moved[2..4].copy_from_slice(&length);
    for firmware in [0_u32, 0xf137_2506] {
        let mut bus = Bus::new();
        assert!(bus.probe(&SOLO[..270]).unwrap().is_none());
        assert_eq!(bus.calls, [] as [Call; 0]);
        bus.reply[24..28].copy_from_slice(&firmware.to_le_bytes());
        let state = bus.probe(&moved).unwrap().unwrap();
        assert_eq!(state.firmware, firmware);
        assert_eq!(state.interfaces.configuration.vendor_interface, 4);
        assert_eq!(
            (
                state.interfaces.playback,
                state.interfaces.capture,
                state.interfaces.vendor
            ),
            (501, 502, 504)
        );
        assert!(bus.receiver_live);
        assert_eq!(bus.calls, startup(4));
    }
}

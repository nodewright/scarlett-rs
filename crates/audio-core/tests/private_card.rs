use audio_core::probe_claims::ProbeInterfaces;
use audio_core::probe_startup::{InitializedSolo, claim_and_initialize_solo};
use audio_core::vendor_exchange::{InitializationTransport, ProbeTransport, Transport};

const SOLO: &[u8; 271] = include_bytes!("fixtures/solo-0645-config.bin");

#[derive(Debug, Eq, PartialEq)]
struct Receipt(u16);

#[derive(Debug, Eq, PartialEq)]
enum Event {
    Allocate,
    Join,
    Release(Receipt),
}

#[derive(Default)]
struct Bus {
    live: bool,
    events: Vec<Event>,
}

impl ProbeInterfaces for Bus {
    type Claim = Receipt;
    type Error = i32;

    fn claim(&mut self, number: u8) -> Result<Receipt, i32> {
        Ok(Receipt(900 + u16::from(number)))
    }

    fn release(&mut self, receipt: Receipt) {
        assert!(!self.live, "card allocation unwind released before join");
        self.events.push(Event::Release(receipt));
    }
}

impl Transport<16> for Bus {
    type Error = i32;

    fn send(&mut self, _: [u8; 8], _: &[u8; 16]) -> Result<usize, i32> {
        Ok(16)
    }

    fn wait_for_ack(&mut self) -> Result<(), i32> {
        assert!(self.live);
        Ok(())
    }

    fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], i32> {
        const FIRMWARE: [u8; 100] = {
            let mut frame = [0; 100];
            frame[0] = 2;
            frame[4] = 84;
            frame[6] = 1;
            frame
        };
        match setup[6] {
            16 => Ok(&[0; 16]),
            100 => Ok(&FIRMWARE),
            _ => Err(-22),
        }
    }
}

impl InitializationTransport for Bus {
    fn read_initial(&mut self, _: [u8; 8]) -> Result<usize, i32> {
        Ok(24)
    }

    fn start_ack_only(&mut self, _: u8) -> Result<(), i32> {
        self.live = true;
        Ok(())
    }
}

impl ProbeTransport for Bus {
    fn stop_ack_and_join(&mut self) {
        assert!(self.live, "join only the live receiver");
        self.events.push(Event::Join);
        self.live = false;
    }
}

impl Bus {
    fn initialize(&mut self) -> InitializedSolo<Receipt> {
        claim_and_initialize_solo((0x1235, 0x8211), true, (0, 0), SOLO, self)
            .unwrap()
            .unwrap()
    }
}

#[test]
fn allocation_refusal_preserves_error_and_quiesces_before_returning_claims() {
    let mut bus = Bus::default();
    let state = bus.initialize();
    let error = String::from("private slot is occupied");
    let result = state.allocate_private_card(&mut bus, |bus| {
        assert!(bus.live);
        bus.events.push(Event::Allocate);
        Err::<(), _>(error)
    });
    assert_eq!(result.unwrap_err(), "private slot is occupied");
    assert_eq!(
        bus.events,
        [
            Event::Allocate,
            Event::Join,
            Event::Release(Receipt(903)),
            Event::Release(Receipt(902)),
            Event::Release(Receipt(901)),
        ],
        "failed card allocation must join and return every receipt"
    );
    assert!(!bus.live);
}

#[test]
fn successful_allocation_hands_back_the_private_card_and_live_attachment() {
    let mut bus = Bus::default();
    let state = bus.initialize();
    let config = state.interfaces.configuration;
    let card = Box::new(72);
    let address = std::ptr::from_ref(card.as_ref());
    let state: audio_core::probe_startup::SoloWithPrivateCard<_, _> = state
        .allocate_private_card(&mut bus, |bus| {
            assert!(bus.live);
            bus.events.push(Event::Allocate);
            Ok::<_, i32>(card)
        })
        .unwrap();
    assert!(std::ptr::eq(state.card.as_ref(), address));
    assert_eq!(state.firmware, 0);
    assert_eq!(state.interfaces.configuration, config);
    assert_eq!(
        [
            state.interfaces.playback,
            state.interfaces.capture,
            state.interfaces.vendor
        ],
        [Receipt(901), Receipt(902), Receipt(903)]
    );
    assert_eq!(bus.events, [Event::Allocate]);
    assert!(bus.live);
}

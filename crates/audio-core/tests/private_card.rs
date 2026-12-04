use audio_core::probe_claims::ProbeInterfaces;
use audio_core::probe_startup::{InitializedSolo, PrivatePcmBackend, claim_and_initialize_solo};
use audio_core::vendor_exchange::{InitializationTransport, ProbeTransport, Transport};

const SOLO: &[u8; 271] = include_bytes!("fixtures/solo-0645-config.bin");

#[derive(Debug, Eq, PartialEq)]
struct Receipt(u16);

#[derive(Debug, Eq, PartialEq)]
enum Event {
    Allocate,
    NewPcm(u8, u8, u8),
    FreeCard(u32, bool),
    Join,
    Release(Receipt),
}

#[derive(Default)]
struct Bus {
    live: bool,
    fail_pcm: Option<(String, bool)>,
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

struct Card {
    cookie: Box<u32>,
    child: bool,
}

impl PrivatePcmBackend for Bus {
    type Card = Card;
    type PcmError = String;

    fn new_pcm(
        &mut self,
        card: &mut Card,
        device: u8,
        playback: u8,
        capture: u8,
    ) -> Result<(), String> {
        assert!(self.live && !card.child);
        self.events.push(Event::NewPcm(device, playback, capture));
        if let Some((error, child)) = self.fail_pcm.take() {
            card.child = child;
            return Err(error);
        }
        card.child = true;
        Ok(())
    }

    fn free_card(&mut self, card: Card) {
        assert!(
            !self.live,
            "free private PCM resources only after receiver join"
        );
        self.events.push(Event::FreeCard(*card.cookie, card.child));
    }
}

#[test]
fn private_pcm_failure_frees_the_card_between_join_and_reverse_release() {
    for attached_child in [false, true] {
        let mut bus = Bus::default();
        let state = bus
            .initialize()
            .allocate_private_card(&mut bus, |_| {
                Ok::<_, i32>(Card {
                    cookie: Box::new(73),
                    child: false,
                })
            })
            .unwrap();
        bus.fail_pcm = Some((String::from("PCM preparation refused"), attached_child));
        assert_eq!(
            state.prepare_duplex_pcm(&mut bus).err().unwrap(),
            "PCM preparation refused"
        );
        assert_eq!(
            bus.events,
            [
                Event::NewPcm(0, 1, 1),
                Event::Join,
                Event::FreeCard(73, attached_child),
                Event::Release(Receipt(903)),
                Event::Release(Receipt(902)),
                Event::Release(Receipt(901)),
            ],
            "failed PCM preparation must retire the receiver, card and every receipt in order"
        );
        assert!(!bus.live);
    }
}

#[test]
fn private_pcm_success_preserves_the_card_and_both_stream_receipts() {
    let mut bus = Bus::default();
    let cookie = Box::new(75);
    let address = std::ptr::from_ref(cookie.as_ref());
    let initialized = bus.initialize();
    let config = initialized.interfaces.configuration;
    let ready = initialized
        .allocate_private_card(&mut bus, |_| {
            Ok::<_, i32>(Card {
                cookie,
                child: false,
            })
        })
        .unwrap()
        .prepare_duplex_pcm(&mut bus)
        .unwrap();
    assert_eq!(bus.events, [Event::NewPcm(0, 1, 1)]);
    assert!(bus.live && ready.card.child);
    assert!(std::ptr::eq(ready.card.cookie.as_ref(), address));
    assert_eq!(ready.firmware, 0);
    assert_eq!(ready.interfaces.configuration, config);
    assert_eq!(
        [
            ready.interfaces.playback,
            ready.interfaces.capture,
            ready.interfaces.vendor
        ],
        [Receipt(901), Receipt(902), Receipt(903)]
    );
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

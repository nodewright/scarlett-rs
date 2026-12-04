use super::*;
use crate::vendor_exchange::{InitializationTransport, Transport};
use crate::{SoloProbeConfiguration, SoloStreamClock};

struct Bus {
    cookie: u64,
    receipts: [u32; 3],
    outcome: Result<(), i32>,
    attach_on_failure: bool,
    step: usize,
}

impl PrivatePcmBackend for Bus {
    type Card = (u64, bool);
    type PcmError = i32;

    fn new_pcm(&mut self, card: &mut Self::Card, device: u8, play: u8, cap: u8) -> Result<(), i32> {
        kani::assert(
            self.step == 0 && *card == (self.cookie, false) && (device, play, cap) == (0, 1, 1),
            "prepare both directions of PCM zero on the original private card once",
        );
        self.step += 1;
        card.1 = self.outcome.is_ok() || self.attach_on_failure;
        self.outcome
    }

    fn free_card(&mut self, card: Self::Card) {
        kani::assert(
            self.step == 2 && card == (self.cookie, self.attach_on_failure),
            "free the original card with its child state after join and before release",
        );
        self.step += 1;
    }
}

impl ProbeInterfaces for Bus {
    type Claim = (u8, u32);
    type Error = i32;

    fn claim(&mut self, _: u8) -> Result<Self::Claim, i32> {
        unreachable!("all siblings were already acquired")
    }

    fn release(&mut self, claim: Self::Claim) {
        let expected = match self.step {
            3 => (3, self.receipts[2]),
            4 => (2, self.receipts[1]),
            5 => (1, self.receipts[0]),
            _ => panic!("released outside private PCM rollback"),
        };
        kani::assert(
            claim == expected,
            "release the exact receipts in reverse order",
        );
        self.step += 1;
    }
}

impl Transport<16> for Bus {
    type Error = i32;
    fn send(&mut self, _: [u8; 8], _: &[u8; 16]) -> Result<usize, i32> {
        unreachable!()
    }
    fn wait_for_ack(&mut self) -> Result<(), i32> {
        unreachable!()
    }
    fn receive(&mut self, _: [u8; 8]) -> Result<&[u8], i32> {
        unreachable!()
    }
}

impl InitializationTransport for Bus {
    fn read_initial(&mut self, _: [u8; 8]) -> Result<usize, i32> {
        unreachable!()
    }
    fn start_ack_only(&mut self, _: u8) -> Result<(), i32> {
        unreachable!()
    }
}

impl ProbeTransport for Bus {
    fn stop_ack_and_join(&mut self) {
        kani::assert(
            self.step == 1 && self.outcome.is_err(),
            "join on PCM refusal only",
        );
        self.step += 1;
    }
}

#[kani::proof]
fn private_duplex_pcm_preserves_handoff_or_frees_before_release() {
    let mut bus = Bus {
        cookie: kani::any(),
        receipts: kani::any(),
        outcome: kani::any(),
        attach_on_failure: kani::any(),
        step: 0,
    };
    let clock = || SoloStreamClock {
        control_interface: kani::any(),
        source_id: kani::any(),
        source_controls: kani::any(),
    };
    let configuration = SoloProbeConfiguration {
        playback_clock: clock(),
        capture_clock: clock(),
        vendor_interface: kani::any(),
    };
    let firmware = kani::any();
    let [p, c, v] = bus.receipts;
    let state = SoloWithPrivateCard {
        interfaces: SoloInterfaceClaims {
            configuration,
            playback: (1, p),
            capture: (2, c),
            vendor: (3, v),
        },
        firmware,
        card: (bus.cookie, false),
    };
    match state.prepare_duplex_pcm(&mut bus) {
        Ok(ready) => {
            let claims = ready.interfaces;
            kani::assert(
                bus.step == 1
                    && bus.outcome.is_ok()
                    && ready.card == (bus.cookie, true)
                    && ready.firmware == firmware
                    && claims.configuration == configuration
                    && (claims.playback, claims.capture, claims.vendor) == ((1, p), (2, c), (3, v)),
                "success preserves the private PCM and full attachment",
            );
            kani::cover!(firmware == 0);
        }
        Err(error) => {
            kani::assert(
                bus.step == 6 && bus.outcome == Err(error),
                "finish rollback and return the original PCM error",
            );
            kani::cover!(bus.attach_on_failure);
            kani::cover!(!bus.attach_on_failure);
        }
    }
}

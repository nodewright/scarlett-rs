use super::{
    ProbeInterfaces, ProbeTransport, SoloInterfaceClaims, SoloWithPrivateCard,
    release_quiescent_siblings,
};

/// Sleepable ALSA operations on a private card. Its PCM children belong to
/// the card; there is no independently owned PCM handle to release.
pub trait PrivatePcmBackend {
    /// The unpublished card allocated on this attachment.
    type Card;
    /// Original PCM allocation or setup error.
    type PcmError;

    /// Create a normal PCM with the requested device number and substream
    /// counts. Retain any needed child reference in the same card. Do not
    /// register the card, install a client or start I/O.
    ///
    /// # Errors
    /// On failure any surviving child must already belong to `card`.
    fn new_pcm(
        &mut self,
        card: &mut Self::Card,
        device: u8,
        playback: u8,
        capture: u8,
    ) -> Result<(), Self::PcmError>;

    /// Synchronously free this unregistered card and all attached children.
    fn free_card(&mut self, card: Self::Card);
}

/// Unpublished card holding PCM 0 and both private substreams. Operators,
/// registration and stream readiness are separate stages.
#[derive(Debug)]
#[must_use]
pub struct SoloWithDuplexPcm<C, Card> {
    /// Validated targets and retained interface receipts.
    pub interfaces: SoloInterfaceClaims<C>,
    /// Previously observed firmware value.
    pub firmware: u32,
    /// Sole owner of the prepared PCM.
    pub card: Card,
}

impl<C, Card> SoloWithPrivateCard<C, Card> {
    /// Prepare PCM 0 with one playback and one capture substream before
    /// publication. Supply the same serialized, powered backend that allocated
    /// the card; only the probe receiver may have I/O outstanding.
    ///
    /// # Errors
    /// Preserve the first PCM error. Join the receiver, free the unpublished
    /// card and its children, then release the siblings in reverse order.
    /// Hold no lock required by the join, card free or nested disconnect.
    pub fn prepare_duplex_pcm<B>(
        mut self,
        backend: &mut B,
    ) -> Result<SoloWithDuplexPcm<C, Card>, B::PcmError>
    where
        B: ProbeInterfaces<Claim = C> + ProbeTransport + PrivatePcmBackend<Card = Card>,
    {
        if let Err(error) = backend.new_pcm(&mut self.card, 0, 1, 1) {
            backend.stop_ack_and_join();
            backend.free_card(self.card);
            release_quiescent_siblings(self.interfaces, backend);
            return Err(error);
        }
        Ok(SoloWithDuplexPcm {
            interfaces: self.interfaces,
            firmware: self.firmware,
            card: self.card,
        })
    }
}

#[cfg(kani)]
mod proofs {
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

        fn new_pcm(
            &mut self,
            card: &mut Self::Card,
            device: u8,
            play: u8,
            cap: u8,
        ) -> Result<(), i32> {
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
                        && (claims.playback, claims.capture, claims.vendor)
                            == ((1, p), (2, c), (3, v)),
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
}

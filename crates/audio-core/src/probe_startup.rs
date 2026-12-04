//! Sibling ownership and firmware discovery during a serialized Solo probe.

use crate::probe_claims::{ProbeInterfaces, SoloInterfaceClaims, claim_solo_probe_interfaces};
use crate::vendor_exchange::{ProbeTransport, Transport, probe_vendor_interface};

mod pcm;
pub use pcm::{PrivatePcmBackend, SoloWithDuplexPcm};

/// Successful firmware discovery with the receiver live and all siblings owned.
#[derive(Debug)]
#[must_use]
pub struct InitializedSolo<C> {
    /// Validated targets and the three backend receipts for this attachment.
    pub interfaces: SoloInterfaceClaims<C>,
    /// Firmware value decoded from the second initialization reply.
    pub firmware: u32,
}

/// A private card and the live attachment that owns it. The caller owns later
/// registration or teardown; allocation alone creates no PCM or userspace entry.
/// The returned stage does not offer card allocation a second time.
///
/// ```compile_fail,E0599
/// use audio_core::probe_claims::ProbeInterfaces;
/// use audio_core::probe_startup::SoloWithPrivateCard;
/// use audio_core::vendor_exchange::ProbeTransport;
///
/// fn retry<B: ProbeInterfaces + ProbeTransport>(
///     ready: SoloWithPrivateCard<B::Claim, u32>, bus: &mut B,
/// ) {
///     let _ = ready.allocate_private_card(bus, |_| Ok::<_, i32>(2));
/// }
/// ```
#[derive(Debug)]
#[must_use]
pub struct SoloWithPrivateCard<C, Card> {
    /// Validated targets and all three receipts held for this card.
    pub interfaces: SoloInterfaceClaims<C>,
    /// Firmware value observed before allocating the card.
    pub firmware: u32,
    /// Unpublished card returned by the allocator.
    pub card: Card,
}

impl<C> InitializedSolo<C> {
    /// Attempt private card allocation on this same powered, serialized attachment.
    /// The allocator must neither publish the card nor start other I/O. On failure
    /// it must leave no card or partial resource for the caller to free.
    /// Success hands the private card, three receipts and observed firmware to
    /// the caller together. Use this stage before any other I/O or client exists,
    /// apart from the receiver started by [`claim_and_initialize_solo`].
    ///
    /// # Errors
    /// On allocation failure return the original error after joining the receiver
    /// and releasing the siblings. Hold no locks needed by either operation.
    pub fn allocate_private_card<B, Card, E>(
        self,
        backend: &mut B,
        allocate: impl FnOnce(&mut B) -> Result<Card, E>,
    ) -> Result<SoloWithPrivateCard<C, Card>, E>
    where
        B: ProbeInterfaces<Claim = C> + ProbeTransport,
    {
        match allocate(backend) {
            Ok(card) => Ok(SoloWithPrivateCard {
                interfaces: self.interfaces,
                firmware: self.firmware,
                card,
            }),
            Err(error) => {
                backend.stop_ack_and_join();
                release_quiescent_siblings(self.interfaces, backend);
                Err(error)
            }
        }
    }
}

/// Acquire the sibling interfaces and initialize ACK-only polling on the
/// discovered vendor interface. The backend represents one fresh attachment
/// with stable configuration, notifications disabled and power held.
/// `Ok(None)` indicates an unsupported probe input or invalid initialization
/// response. On any unsuccessful return the probe owns no new claims. Any
/// attempted receiver startup is joined before releasing the vendor, capture
/// and playback receipts. The caller must not hold locks needed by a join
/// or by a synchronous sibling disconnect. On success the caller owns later
/// teardown, including quiescing I/O before releasing any interface. Firmware
/// discovery does not select a streaming alternate setting or establish a rate.
///
/// # Errors
/// Return the original claim or transport error.
pub fn claim_and_initialize_solo<B, E>(
    usb_ids: (u16, u16),
    high_speed: bool,
    callback: (u8, u8),
    configuration: &[u8],
    backend: &mut B,
) -> Result<Option<InitializedSolo<B::Claim>>, E>
where
    B: ProbeInterfaces<Error = E> + ProbeTransport + Transport<16, Error = E>,
{
    let Some(interfaces) =
        claim_solo_probe_interfaces(usb_ids, high_speed, callback, configuration, backend)?
    else {
        return Ok(None);
    };
    let result = probe_vendor_interface(interfaces.configuration.vendor_interface, backend);
    if let Ok(Some(firmware)) = result {
        return Ok(Some(InitializedSolo {
            interfaces,
            firmware,
        }));
    }
    // Vendor startup has already joined any attempted receiver on this path.
    release_quiescent_siblings(interfaces, backend);
    result.map(|_| None)
}

fn release_quiescent_siblings<B: ProbeInterfaces>(
    interfaces: SoloInterfaceClaims<B::Claim>,
    backend: &mut B,
) {
    backend.release(interfaces.vendor);
    backend.release(interfaces.capture);
    backend.release(interfaces.playback);
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::vendor_exchange::InitializationTransport;

    struct Bus {
        fault: u8,
        error: i32,
        malformed: bool,
        cookies: [u32; 3],
        reply: [u8; 100],
        acquisitions: usize,
        operations: u8,
        live: bool,
        joined: bool,
    }

    impl Bus {
        // true = successful operation, false = malformed transfer outcome.
        fn attempt(&mut self, index: u8, can_be_malformed: bool) -> Result<bool, i32> {
            assert_eq!(self.operations, index);
            self.operations += 1;
            if self.fault != index {
                Ok(true)
            } else if can_be_malformed && self.malformed {
                Ok(false)
            } else {
                Err(self.error)
            }
        }
    }

    impl ProbeInterfaces for Bus {
        type Claim = (u8, u32);
        type Error = i32;

        fn claim(&mut self, number: u8) -> Result<Self::Claim, i32> {
            let index = self.acquisitions;
            assert_eq!(number, [1, 2, 3][index]);
            self.attempt(number - 1, false)?;
            self.acquisitions += 1;
            Ok((number, self.cookies[index]))
        }

        fn release(&mut self, receipt: Self::Claim) {
            kani::assert(!self.live, "release requires a quiescent receiver");
            self.acquisitions -= 1;
            let index = self.acquisitions;
            kani::assert(
                receipt == ([1, 2, 3][index], self.cookies[index]),
                "release consumes the most recent remaining receipt",
            );
        }
    }

    impl InitializationTransport for Bus {
        fn read_initial(&mut self, setup: [u8; 8]) -> Result<usize, i32> {
            assert_eq!(self.acquisitions, 3);
            assert_eq!(setup[4], 3);
            Ok(if self.attempt(3, true)? { 24 } else { 25 })
        }

        fn start_ack_only(&mut self, number: u8) -> Result<(), i32> {
            assert_eq!(number, 3);
            self.live = true; // An error may leave partial startup to be joined.
            self.attempt(4, false).map(|_| ())
        }
    }

    impl ProbeTransport for Bus {
        fn stop_ack_and_join(&mut self) {
            assert!(self.live && !self.joined && self.acquisitions == 3);
            self.joined = true;
            self.live = false;
        }
    }

    impl Transport<16> for Bus {
        type Error = i32;

        fn send(&mut self, setup: [u8; 8], frame: &[u8; 16]) -> Result<usize, i32> {
            assert!(self.live && setup[4] == 3);
            let index = match frame[0] {
                0 => 5,
                2 => 8,
                _ => panic!("unexpected initialization command"),
            };
            Ok(if self.attempt(index, true)? { 16 } else { 15 })
        }

        fn wait_for_ack(&mut self) -> Result<(), i32> {
            assert!(self.live && matches!(self.operations, 6 | 9));
            self.attempt(self.operations, false).map(|_| ())
        }

        fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], i32> {
            assert!(self.live && setup[4] == 3);
            let index = match setup[6] {
                16 => 7,
                100 => 10,
                _ => panic!("unexpected initialization reply length"),
            };
            if !self.attempt(index, true)? {
                return Ok(&[]);
            }
            Ok(if index == 7 {
                &[0; 16]
            } else {
                self.reply.as_slice()
            })
        }
    }

    #[kani::proof]
    fn private_card_allocation_preserves_handoff_or_joins_and_releases() {
        // Start at the successful firmware handoff checked by the startup proof.
        // Receipt identity includes an opaque backend cookie, not just a role.
        let cookies: [u32; 3] = kani::any();
        let targets: [u8; 7] = kani::any();
        let configuration = crate::SoloProbeConfiguration {
            playback_clock: crate::SoloStreamClock {
                control_interface: targets[0],
                source_id: targets[1],
                source_controls: targets[2],
            },
            capture_clock: crate::SoloStreamClock {
                control_interface: targets[3],
                source_id: targets[4],
                source_controls: targets[5],
            },
            vendor_interface: targets[6],
        };
        let receipts = [(1, cookies[0]), (2, cookies[1]), (3, cookies[2])];
        let firmware = kani::any();
        let state = InitializedSolo {
            interfaces: SoloInterfaceClaims {
                configuration,
                playback: receipts[0],
                capture: receipts[1],
                vendor: receipts[2],
            },
            firmware,
        };
        let mut bus = Bus {
            fault: u8::MAX,
            error: 0,
            malformed: false,
            cookies,
            reply: [0; 100],
            acquisitions: 3,
            operations: 11,
            live: true,
            joined: false,
        };
        let allocation: Result<u64, i32> = kani::any();
        let mut called = false;
        let result = state.allocate_private_card(&mut bus, |bus| {
            called = true;
            kani::assert(
                bus.live && !bus.joined && bus.acquisitions == 3,
                "allocate with the receiver and all claims still live",
            );
            allocation
        });
        kani::assert(
            called && bus.operations == 11,
            "attempt the allocator without issuing USB commands",
        );
        let success = allocation.is_ok();
        if let Ok(state) = result {
            let c = state.interfaces;
            kani::assert(
                allocation == Ok(state.card)
                    && state.firmware == firmware
                    && c.configuration == configuration
                    && [c.playback, c.capture, c.vendor] == receipts,
                "hand off the allocated card and unchanged initialized attachment",
            );
        } else {
            kani::assert(
                result.err() == allocation.err(),
                "preserve the allocator error",
            );
        }
        kani::assert(
            bus.live == success
                && bus.joined != success
                && bus.acquisitions == if success { 3 } else { 0 },
            "only a successful card allocation retains the receiver and claims",
        );
        kani::cover!(success && firmware == 0 && targets[6] == 4);
        kani::cover!(allocation == Err(-16) && bus.joined && bus.acquisitions == 0);
    }

    #[kani::proof]
    #[kani::unwind(26)]
    fn unsuccessful_startup_joins_before_releasing_every_claim() {
        let fault = kani::any();
        let malformed = kani::any();
        let high = kani::any();
        let cookies = kani::any();
        let error = kani::any();
        let firmware: u32 = kani::any();
        let mut reply = [0; 100];
        reply[..8].copy_from_slice(&[2, 0, 0, 0, 84, 0, 1, 0]);
        reply[24..28].copy_from_slice(&firmware.to_le_bytes());
        let mut bus = Bus {
            fault,
            error,
            malformed,
            cookies,
            reply,
            acquisitions: 0,
            operations: 0,
            live: false,
            joined: false,
        };
        let bytes = include_bytes!("../tests/fixtures/solo-0645-config.bin");
        let result = claim_and_initialize_solo((0x1235, 0x8211), high, (0, 0), bytes, &mut bus);
        let observed = result.map(|state| {
            state.map(|s| {
                let c = s.interfaces;
                (
                    s.firmware,
                    c.configuration.vendor_interface,
                    [c.playback, c.capture, c.vendor],
                )
            })
        });
        let invalid = malformed && matches!(fault, 3 | 5 | 7 | 8 | 10);
        let success = high && fault >= 11;
        let expected = if !high {
            Ok(None)
        } else if success {
            Ok(Some((
                firmware,
                3,
                [(1, cookies[0]), (2, cookies[1]), (3, cookies[2])],
            )))
        } else if invalid {
            Ok(None)
        } else {
            Err(error)
        };
        let calls = if !high {
            0
        } else if success {
            11
        } else {
            fault + 1
        };
        kani::assert(
            observed == expected
                && bus.live == success
                && bus.joined == (high && (4..11).contains(&fault))
                && bus.operations == calls
                && bus.acquisitions == if success { 3 } else { 0 },
            "exact startup result and ownership after ordered rollback or handoff",
        );
        kani::cover!(!high && bus.operations == 0);
        kani::cover!(high && fault == 2 && observed.is_err());
        kani::cover!(high && fault == 3 && invalid && !bus.joined);
        kani::cover!(high && fault == 4 && bus.joined);
        kani::cover!(high && fault == 10 && invalid && bus.joined);
        kani::cover!(success && firmware == 0);
    }
}

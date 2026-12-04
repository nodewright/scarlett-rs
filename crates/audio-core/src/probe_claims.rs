//! Acquire the stream and vendor siblings of one Solo `AudioControl` callback.

use crate::{SoloProbeConfiguration, solo_probe_configuration};

/// Sleepable operations under the device's probe and configuration guards.
pub trait ProbeInterfaces {
    /// Receipt for a newly acquired interface on this attachment.
    type Claim;
    /// Original backend failure, including refusal by an existing owner.
    type Error;

    /// Claim the given interface without displacing another driver.
    ///
    /// # Errors
    /// On refusal return the backend error with no new claim outstanding.
    fn claim(&mut self, number: u8) -> Result<Self::Claim, Self::Error>;

    /// Release this exact acquisition. The caller must not hold locks needed
    /// by a synchronous sibling disconnect. That callback must neither
    /// release the same claim again nor destroy the in-progress probe.
    fn release(&mut self, claimed: Self::Claim);
}

/// Successful sibling acquisitions, before vendor initialization or ALSA
/// publication. A claim alone does not establish an active alternate setting
/// or a runtime-power reference. The caller owns later unwind and disconnect
/// coordination, including quiescing any I/O before releasing its interfaces.
#[derive(Debug)]
#[must_use]
pub struct SoloInterfaceClaims<C> {
    /// Targets resolved on the same attachment as the claims.
    pub configuration: SoloProbeConfiguration,
    /// Playback interface 1.
    pub playback: C,
    /// Capture interface 2.
    pub capture: C,
    /// The resolved notification interface, which need not be interface 3.
    pub vendor: C,
}

/// Claim siblings for a fresh, serialized probe. All inputs and the backend
/// must refer to the same live device and stable configuration. An unmatched
/// callback or incompatible configuration yields `Ok(None)` before any
/// claim. `Ok(Some(claims))` hands all three receipts to the caller. The
/// callback's own interface is never claimed or released here.
///
/// # Errors
/// Return the first claim error after releasing earlier acquisitions in
/// reverse order.
pub fn claim_solo_probe_interfaces<B: ProbeInterfaces>(
    usb_ids: (u16, u16),
    high_speed: bool,
    callback: (u8, u8),
    configuration: &[u8],
    backend: &mut B,
) -> Result<Option<SoloInterfaceClaims<B::Claim>>, B::Error> {
    let Some(configuration) =
        solo_probe_configuration(usb_ids, high_speed, callback, configuration)
    else {
        return Ok(None);
    };
    let playback = backend.claim(1)?;
    let capture = match backend.claim(2) {
        Ok(claim) => claim,
        Err(error) => {
            backend.release(playback);
            return Err(error);
        }
    };
    let vendor = match backend.claim(configuration.vendor_interface) {
        Ok(claim) => claim,
        Err(error) => {
            backend.release(capture);
            backend.release(playback);
            return Err(error);
        }
    };
    Ok(Some(SoloInterfaceClaims {
        configuration,
        playback,
        capture,
        vendor,
    }))
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::SoloStreamClock;

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum Call {
        Claim(u8),
        Release(u8, u16),
    }

    struct Recorder {
        replies: [Result<u16, i32>; 3],
        calls: [Option<Call>; 5],
        count: usize,
    }

    impl Recorder {
        fn record(&mut self, call: Call) {
            self.calls[self.count] = Some(call);
            self.count += 1;
        }
    }

    impl ProbeInterfaces for Recorder {
        type Claim = (u8, u16);
        type Error = i32;

        fn claim(&mut self, number: u8) -> Result<Self::Claim, Self::Error> {
            // Claims precede any rollback. A later or extra claim fails the
            // trace assertion (or exceeds the backend's three responses).
            let reply = self.replies[self.count];
            self.record(Call::Claim(number));
            reply.map(|cookie| (number, cookie))
        }

        fn release(&mut self, (number, cookie): Self::Claim) {
            self.record(Call::Release(number, cookie));
        }
    }

    #[kani::proof]
    #[kani::unwind(26)]
    fn sibling_claims_hand_off_or_release_only_the_acquired_receipts() {
        let stock = include_bytes!("../tests/fixtures/solo-0645-config.bin");
        // Drop two opaque CS_ENDPOINT descriptors and insert an unrelated
        // interface. Either interface number 3 or 4 can identify the vendor.
        let mut bytes = [0; 264];
        bytes[..192].copy_from_slice(&stock[..192]);
        bytes[192..239].copy_from_slice(&stock[200..247]);
        let (vendor, other) = if kani::any() { (4, 3) } else { (3, 4) };
        bytes[239..248].copy_from_slice(&[9, 4, other, 0, 0, 0xfe, 0, 0, 0]);
        bytes[248..].copy_from_slice(&stock[255..]);
        bytes[250] = vendor;
        bytes[2..4].copy_from_slice(&264u16.to_le_bytes());
        bytes[4] = 5;
        bytes[149] = kani::any();
        let ids = kani::any();
        let high = kani::any();
        let callback = kani::any();
        let replies = kani::any();
        let mut bus = Recorder {
            replies,
            calls: [None; 5],
            count: 0,
        };
        let result = claim_solo_probe_interfaces(ids, high, callback, &bytes, &mut bus);
        let admitted = ids == (0x1235, 0x8211) && high && callback == (0, 0) && bytes[149] == 0;
        let actual =
            result.map(|claims| claims.map(|c| (c.configuration, c.playback, c.capture, c.vendor)));
        let p = Some(Call::Claim(1));
        let c = Some(Call::Claim(2));
        let v = Some(Call::Claim(vendor));
        let (expected, calls) = match (admitted, replies) {
            (false, _) => (Ok(None), [None; 5]),
            (true, [Err(e), _, _]) => (Err(e), [p, None, None, None, None]),
            (true, [Ok(a), Err(e), _]) => (Err(e), [p, c, Some(Call::Release(1, a)), None, None]),
            (true, [Ok(a), Ok(b), Err(e)]) => (
                Err(e),
                [
                    p,
                    c,
                    v,
                    Some(Call::Release(2, b)),
                    Some(Call::Release(1, a)),
                ],
            ),
            (true, [Ok(a), Ok(b), Ok(d)]) => {
                let clock = SoloStreamClock {
                    control_interface: 0,
                    source_id: 0x29,
                    source_controls: 7,
                };
                let cfg = SoloProbeConfiguration {
                    playback_clock: clock,
                    capture_clock: clock,
                    vendor_interface: vendor,
                };
                (
                    Ok(Some((cfg, (1, a), (2, b), (vendor, d)))),
                    [p, c, v, None, None],
                )
            }
        };
        kani::assert(
            actual == expected && bus.calls == calls,
            "exact admission, ownership transfer, failure and rollback trace",
        );
        kani::cover!(!admitted && bus.count == 0);
        kani::cover!(actual.is_err() && bus.count == 1);
        kani::cover!(actual.is_err() && bus.count == 3);
        kani::cover!(actual.is_err() && bus.count == 5 && vendor == 4);
        kani::cover!(matches!(actual, Ok(Some(_))) && vendor == 3);
        kani::cover!(matches!(actual, Ok(Some(_))) && vendor == 4);
    }
}

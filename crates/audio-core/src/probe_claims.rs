//! Acquire the stream and vendor siblings of one Solo AudioControl callback.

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
    /// by a synchronous sibling disconnect. The backend must distinguish
    /// partial probe cleanup from teardown of a published device.
    fn release(&mut self, claimed: Self::Claim);
}

/// Successful sibling acquisitions, before vendor initialization or ALSA
/// publication. The caller owns later unwind and disconnect coordination.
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
/// claim. The callback's own interface is never claimed or released here.
///
/// # Errors
/// Return the first claim error after releasing earlier acquisitions in
/// reverse order. A successful return hands all three receipts to the caller.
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
    let capture = backend.claim(2)?;
    let vendor = backend.claim(configuration.vendor_interface)?;
    Ok(Some(SoloInterfaceClaims {
        configuration,
        playback,
        capture,
        vendor,
    }))
}

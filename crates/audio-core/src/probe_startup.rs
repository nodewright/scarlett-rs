//! Sibling ownership and firmware discovery during a serialized Solo probe.

use crate::probe_claims::{ProbeInterfaces, SoloInterfaceClaims, claim_solo_probe_interfaces};
use crate::vendor_exchange::{ProbeTransport, Transport, probe_vendor_interface};

/// Successful firmware discovery with the receiver live and all siblings owned.
#[derive(Debug)]
#[must_use]
pub struct InitializedSolo<C> {
    /// Validated targets and the three backend receipts for this attachment.
    pub interfaces: SoloInterfaceClaims<C>,
    /// Firmware value decoded from the second initialization reply.
    pub firmware: u32,
}

/// Acquire the sibling interfaces and initialize ACK-only polling on the
/// discovered vendor interface. The backend represents one fresh attachment
/// with stable configuration, notifications disabled and power held.
/// `Ok(None)` indicates an unsupported probe input or invalid initialization
/// response. On success the caller owns later teardown and publication.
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
    let firmware = probe_vendor_interface(interfaces.configuration.vendor_interface, backend)?;
    Ok(firmware.map(|firmware| InitializedSolo {
        interfaces,
        firmware,
    }))
}

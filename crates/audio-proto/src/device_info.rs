//! The fixed 64-byte v1 `GET_INFO` reply.
use crate::DeviceCaps;

/// Transport-specific observations available to a producer.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Transport {
    /// USB identity and active packing, when established.
    Usb {
        /// Vendor and product IDs.
        ids: Option<(u16, u16)>,
        /// Active microframes per URB.
        nr_packs: Option<u32>,
    },
    /// PCIe has neither USB IDs nor USB packing.
    Pcie,
}

/// Decoded v1 fields. Unavailable observations never acquire a default value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InfoFields {
    /// Raw output discriminator (1 USB, 2 PCIe).
    pub transport: u32,
    /// Established USB vendor and product IDs.
    pub usb_ids: Option<(u16, u16)>,
    /// Advertised bits, including ones this reader does not know.
    pub caps: DeviceCaps,
    /// Observed active stream rate in Hz.
    pub rate_hz: Option<u32>,
    /// Observed active USB packing.
    pub nr_packs: Option<u32>,
    /// Observed active period size in frames.
    pub period_frames: Option<u32>,
}

/// The v1 ioctl copy envelope, including its reserved tail.
#[repr(C, align(8))]
pub struct DeviceInfo {
    words: [[u8; 4]; 16],
}

impl DeviceInfo {
    /// Encode established observations into the fixed v1.0 envelope.
    #[must_use]
    pub const fn new(_: Transport, _: DeviceCaps, _: Option<u32>, _: Option<u32>) -> Self {
        Self {
            words: [[0; 4]; 16],
        }
    }

    /// All initialized bytes, including the reserved tail.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8] {
        self.words.as_flattened()
    }

    /// Decode the known prefix of a complete v1 GET reply.
    #[must_use]
    pub fn decode(_: &[u8]) -> Option<InfoFields> {
        None
    }
}

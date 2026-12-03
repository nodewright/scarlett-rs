//! The fixed 64-byte v1 `GET_INFO` reply.
use crate::DeviceCaps;

const MAGIC: u32 = 0x5343_5253;
const VERSION: u32 = 0x0001_0000;
const DEFINED: u32 = 48;
const EXTENT: usize = 64;

// Option::unwrap_or is not const on the pinned product compiler.
const fn wire_value<T: Copy>(observed: Option<T>, zero: T) -> T {
    match observed {
        Some(value) => value,
        None => zero,
    }
}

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
    /// PCI Express has neither USB IDs nor USB packing.
    Pcie,
}

/// Decoded v1 fields. Unavailable observations never acquire a default value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InfoFields {
    /// Raw output discriminator (1 USB, 2 PCI Express).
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
    pub const fn new(
        transport: Transport,
        caps: DeviceCaps,
        rate_hz: Option<u32>,
        period_frames: Option<u32>,
    ) -> Self {
        let (kind, ids, packs): (u32, _, _) = match transport {
            Transport::Usb { ids, nr_packs } => (1, ids, nr_packs),
            Transport::Pcie => (2, None, None),
        };
        let valid = (ids.is_some() as u32)
            | ((rate_hz.is_some() as u32) << 1)
            | ((packs.is_some() as u32) << 2)
            | ((period_frames.is_some() as u32) << 3);
        let (vid, pid) = wire_value(ids, (0, 0));
        let [v0, v1] = vid.to_le_bytes();
        let [p0, p1] = pid.to_le_bytes();
        let [c0, c1, c2, c3, c4, c5, c6, c7] = caps.0.to_le_bytes();
        Self {
            words: [
                MAGIC.to_le_bytes(),
                VERSION.to_le_bytes(),
                DEFINED.to_le_bytes(),
                [0; 4],
                kind.to_le_bytes(),
                [v0, v1, p0, p1],
                [c0, c1, c2, c3],
                [c4, c5, c6, c7],
                wire_value(rate_hz, 0).to_le_bytes(),
                wire_value(packs, 0).to_le_bytes(),
                wire_value(period_frames, 0).to_le_bytes(),
                valid.to_le_bytes(),
                [0; 4],
                [0; 4],
                [0; 4],
                [0; 4],
            ],
        }
    }

    /// All initialized bytes, including the reserved tail.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8] {
        self.words.as_flattened()
    }

    /// Decode the known prefix of a complete v1 GET reply. The size declared
    /// by the producer must fit the old ioctl even in a larger caller buffer.
    /// Unknown output bits and append-only fields do not affect known fields.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<InfoFields> {
        let (words, _) = bytes.as_chunks::<4>();
        Self {
            words: *words.first_chunk::<16>()?,
        }
        .fields()
    }

    fn word(&self, index: usize) -> u32 {
        u32::from_le_bytes(self.words[index])
    }

    fn fields(&self) -> Option<InfoFields> {
        if self.word(0) != MAGIC
            || self.word(1) >> 16 != VERSION >> 16
            || !(DEFINED..=64).contains(&self.word(2))
        {
            return None;
        }
        let transport = self.word(4);
        let [v0, v1, p0, p1] = self.words[5];
        let caps = u64::from(self.word(6)) | (u64::from(self.word(7)) << 32);
        let valid = self.word(11);
        let usb_valid = if transport == 1 { valid } else { 0 };
        Some(InfoFields {
            transport,
            usb_ids: (usb_valid & 1 != 0)
                .then_some((u16::from_le_bytes([v0, v1]), u16::from_le_bytes([p0, p1]))),
            caps: DeviceCaps(caps),
            rate_hz: (valid & 2 != 0).then_some(self.word(8)),
            nr_packs: (usb_valid & 4 != 0).then_some(self.word(9)),
            period_frames: (valid & 8 != 0).then_some(self.word(10)),
        })
    }
}

// Each word is four wire bytes, not a native-endian u32. Check the actual
// constructor at compile time so a field reorder cannot silently change v1.
const _: () = {
    assert!(size_of::<DeviceInfo>() == EXTENT && align_of::<DeviceInfo>() == 8);
    assert!(core::mem::offset_of!(DeviceInfo, words) == 0);
    let usb = Transport::Usb {
        ids: Some((20, 22)),
        nr_packs: Some(36),
    };
    let wire = DeviceInfo::new(usb, DeviceCaps(24), Some(32), Some(40));
    let b = wire.as_bytes();
    assert!(b[0] == 0x53 && b[6] == 1 && b[8] == 48 && b[12] == 0);
    assert!(b[16] == 1 && b[20] == 20 && b[22] == 22 && b[24] == 24);
    assert!(b[32] == 32 && b[36] == 36 && b[40] == 40 && b[44] == 15);
};

#[cfg(kani)]
mod proofs {
    use super::{DeviceCaps, DeviceInfo, Transport};

    #[kani::proof]
    fn encoder_initializes_every_wire_byte() {
        let transport: Transport = kani::any();
        let caps: u64 = kani::any();
        let rate: Option<u32> = kani::any();
        let period: Option<u32> = kani::any();
        let wire = DeviceInfo::new(transport, DeviceCaps(caps), rate, period);
        let b = wire.as_bytes();
        let (kind, ids, packs): (u32, _, _) = match transport {
            Transport::Usb { ids, nr_packs } => (1, ids, nr_packs),
            Transport::Pcie => (2, None, None),
        };
        let (vid, pid) = ids.unwrap_or_default();
        let bits = u32::from(ids.is_some())
            + 2 * u32::from(rate.is_some())
            + 4 * u32::from(packs.is_some())
            + 8 * u32::from(period.is_some());
        assert_eq!(b.len(), 64);
        assert_eq!(
            b[..16],
            [0x53, 0x52, 0x43, 0x53, 0, 0, 1, 0, 48, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(b[16..20], kind.to_le_bytes());
        assert_eq!(b[20..22], vid.to_le_bytes());
        assert_eq!(b[22..24], pid.to_le_bytes());
        assert_eq!(b[24..32], caps.to_le_bytes());
        assert_eq!(b[32..36], rate.unwrap_or_default().to_le_bytes());
        assert_eq!(b[36..40], packs.unwrap_or_default().to_le_bytes());
        assert_eq!(b[40..44], period.unwrap_or_default().to_le_bytes());
        assert_eq!(b[44..48], bits.to_le_bytes());
        assert_eq!(b[48..64], [0; 16]);
        kani::cover!(kind == 1 && bits == 15 && caps >> 63 == 1);
        kani::cover!(kind == 2 && bits == 2 && rate == Some(0));
    }

    #[kani::proof]
    fn reader_checks_extent_and_only_decodes_valid_v1_fields() {
        let b: [u8; 65] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= b.len());
        let got = DeviceInfo::decode(&b[..len]);
        let word = |offset: usize| u32::from_le_bytes(b[offset..offset + 4].try_into().unwrap());
        let fits = len >= 64
            && word(0) == 0x5343_5253
            && b[6..8] == [1, 0]
            && (48..=64).contains(&word(8));
        assert_eq!(got.is_some(), fits);
        if let Some(fields) = got {
            let valid = b[44];
            assert_eq!(fields.transport, word(16));
            let usb = word(16) == 1;
            let ids = (
                u16::from_le_bytes([b[20], b[21]]),
                u16::from_le_bytes([b[22], b[23]]),
            );
            assert_eq!(fields.usb_ids, (usb && valid & 1 != 0).then_some(ids));
            assert_eq!(
                fields.caps.0,
                u64::from_le_bytes(b[24..32].try_into().unwrap())
            );
            assert_eq!(fields.rate_hz, (valid & 2 != 0).then_some(word(32)));
            assert_eq!(fields.nr_packs, (usb && valid & 4 != 0).then_some(word(36)));
            assert_eq!(fields.period_frames, (valid & 8 != 0).then_some(word(40)));
            kani::cover!(len == 65 && word(8) == 64 && b[4] != 0 && b[63] != 0);
            kani::cover!(!usb && valid == 0xff && fields.usb_ids.is_none());
        }
        kani::cover!(len == 63 && !fits);
        kani::cover!(len == 65 && word(8) == 65 && !fits);
    }
}

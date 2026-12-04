//! Fixed v1 control and stream-tuning inputs. Successful decoding establishes
//! wire validity; the driver must still check the attachment, capability and
//! lifecycle before it changes anything.

// Both v1 requests consist of two operation words and two must-be-zero words.
// Store little-endian bytes so serializing never exposes native struct padding.
#[repr(C, align(4))]
struct Input {
    words: [[u8; 4]; 4],
}

impl Input {
    const fn new(first: u32, second: u32) -> Self {
        Self {
            words: [first.to_le_bytes(), second.to_le_bytes(), [0; 4], [0; 4]],
        }
    }

    fn decode(bytes: &[u8]) -> Option<(u32, u32)> {
        if bytes.len() != 16 {
            return None;
        }
        let (words, _) = bytes.as_chunks::<4>();
        let [first, second, reserved0, reserved1] = *words.first_chunk::<4>()?;
        if reserved0 != [0; 4] || reserved1 != [0; 4] {
            return None;
        }
        Some((u32::from_le_bytes(first), u32::from_le_bytes(second)))
    }
}

/// Controls accepted by the ordinary, non-persistent setter.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Control {
    /// Mic input Air.
    Air,
    /// Instrument mode on input 2.
    Inst,
    /// Direct monitoring.
    DirectMonitor,
}

impl Control {
    /// Does this attachment's established capability mask support this setter?
    #[must_use]
    pub const fn supported_by(self, caps: crate::DeviceCaps) -> bool {
        let capability = match self {
            Self::Air => crate::Capability::MicAir,
            Self::Inst => crate::Capability::InstHiZ,
            Self::DirectMonitor => crate::Capability::DirectMonitor,
        };
        caps.supports(capability)
    }
}

/// A v1 `IOC_SET_CONTROL` payload.
#[repr(C)]
pub struct ControlCmd(Input);

impl ControlCmd {
    /// Encode a request for one ordinary control.
    #[must_use]
    pub const fn new(control: Control, enabled: bool) -> Self {
        let id = match control {
            Control::Air => 1,
            Control::Inst => 2,
            Control::DirectMonitor => 3,
        };
        Self(Input::new(id, enabled as u32))
    }

    /// The initialized 16-byte request.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8] {
        self.0.words.as_flattened()
    }

    /// Validate the complete input before returning an operation.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<(Control, bool)> {
        let (id, value) = Input::decode(bytes)?;
        let control = match id {
            1 => Control::Air,
            2 => Control::Inst,
            3 => Control::DirectMonitor,
            _ => return None,
        };
        match value {
            0 => Some((control, false)),
            1 => Some((control, true)),
            _ => None,
        }
    }
}

/// A v1 `IOC_SET_STREAM_TUNING` payload.
#[repr(C)]
pub struct StreamTuning(Input);

impl StreamTuning {
    /// Encode a supported pair of microframes per URB and URBs per direction.
    #[must_use]
    pub const fn new(nr_packs: u32, queue_depth: u32) -> Option<Self> {
        if Self::supported(nr_packs, queue_depth) {
            Some(Self(Input::new(nr_packs, queue_depth)))
        } else {
            None
        }
    }

    /// The initialized 16-byte request.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8] {
        self.0.words.as_flattened()
    }

    /// Return the validated packing and per-direction queue depth.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<(u32, u32)> {
        let (nr_packs, queue_depth) = Input::decode(bytes)?;
        Self::supported(nr_packs, queue_depth).then_some((nr_packs, queue_depth))
    }

    const fn supported(nr_packs: u32, queue_depth: u32) -> bool {
        matches!(nr_packs, 1 | 2 | 4) && matches!(queue_depth, 4..=6)
    }
}

const _: () = {
    assert!(size_of::<ControlCmd>() == 16 && align_of::<ControlCmd>() == 4);
    assert!(size_of::<StreamTuning>() == 16 && align_of::<StreamTuning>() == 4);
    assert!(core::mem::offset_of!(Input, words) == 0);
    let c = ControlCmd::new(Control::Inst, true);
    let b = c.as_bytes();
    assert!(b[0] == 2 && b[4] == 1 && b[8] == 0 && b[12] == 0);
    let t = StreamTuning::new(1, 5).unwrap();
    let b = t.as_bytes();
    assert!(b[0] == 1 && b[4] == 5 && b[8] == 0 && b[12] == 0);
};

#[cfg(kani)]
mod proofs {
    use super::{Control, ControlCmd, StreamTuning};

    fn word(bytes: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    }

    #[kani::proof]
    fn control_wire_admits_only_three_boolean_operations() {
        let control: Control = kani::any();
        let enabled: bool = kani::any();
        let cmd = ControlCmd::new(control, enabled);
        let encoded = cmd.as_bytes();
        assert_eq!(encoded.len(), 16);
        let id = match control {
            Control::Air => 1,
            Control::Inst => 2,
            Control::DirectMonitor => 3,
        };
        assert_eq!(word(encoded, 0), id);
        assert_eq!(word(encoded, 4), u32::from(enabled));
        assert_eq!(encoded[8..16], [0; 8]);

        let bytes: [u8; 20] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        let op = ControlCmd::decode(&bytes[..len]);
        let id = word(&bytes, 0);
        let value = word(&bytes, 4);
        let allowed = len == 16 && (1..=3).contains(&id) && value <= 1 && bytes[8..16] == [0; 8];
        assert_eq!(op.is_some(), allowed);
        if let Some((switch, on)) = op {
            assert!(matches!(
                (switch, id),
                (Control::Air, 1) | (Control::Inst, 2) | (Control::DirectMonitor, 3)
            ));
            assert_eq!(on, value == 1);
        }
        kani::cover!(op == Some((Control::DirectMonitor, true)));
        kani::cover!(op == Some((Control::Air, false)));
        kani::cover!(len == 16 && id == 4 && value == 0 && bytes[8..16] == [0; 8]);
    }

    #[kani::proof]
    fn tuning_wire_admits_exact_packing_and_depth_pairs() {
        let bytes: [u8; 20] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        let packing = word(&bytes, 0);
        let depth = word(&bytes, 4);
        let pair_ok = packing.is_power_of_two() && packing <= 4 && depth >= 4 && depth <= 6;
        let tuning = StreamTuning::new(packing, depth);
        assert_eq!(tuning.is_some(), pair_ok);
        if let Some(tuning) = tuning {
            let encoded = tuning.as_bytes();
            assert_eq!(encoded.len(), 16);
            assert_eq!(encoded[..8], bytes[..8]);
            assert_eq!(encoded[8..16], [0; 8]);
        }
        let decoded = StreamTuning::decode(&bytes[..len]);
        let allowed = pair_ok && len == 16 && bytes[8..16] == [0; 8];
        assert_eq!(decoded, allowed.then_some((packing, depth)));
        kani::cover!(decoded == Some((1, 4)));
        kani::cover!(decoded == Some((4, 6)));
        kani::cover!(len == 16 && packing == 2 && depth == 0 && bytes[8..16] == [0; 8]);
    }
}

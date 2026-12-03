//! The fixed 32-byte v1 `GET_CONTROLS` reply.

use crate::output_header::{self, MAGIC, VERSION};

const DEFINED: u32 = 24;
const EXTENT: u32 = 32;

const fn wire_bits(readback: Option<bool>, bit: u32) -> (u32, u32) {
    match readback {
        None => (0, 0),
        Some(false) => (bit, 0),
        Some(true) => (bit, bit),
    }
}

fn observation(verified: u32, values: u32, bit: u32) -> Option<bool> {
    (verified & bit != 0).then_some(values & bit != 0)
}

/// Readback on this attachment. `None` means there is no verified value,
/// independently of whether the device advertises the capability.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct ControlReadback {
    /// Air enabled on the mic input.
    pub air_enabled: Option<bool>,
    /// Instrument mode enabled on input 2.
    pub inst_enabled: Option<bool>,
    /// Direct Monitor enabled.
    pub direct_monitor_enabled: Option<bool>,
    /// Mass-storage mode **disabled**. Reading this bit does not change it.
    pub msd_disabled: Option<bool>,
}

/// Initialized v1 ioctl copy envelope.
#[repr(C, align(4))]
pub struct ControlState {
    words: [[u8; 4]; 8],
}

impl ControlState {
    /// Encode independently verified switch readbacks.
    #[must_use]
    pub const fn new(readback: ControlReadback) -> Self {
        let air = wire_bits(readback.air_enabled, 1);
        let inst = wire_bits(readback.inst_enabled, 2);
        let direct = wire_bits(readback.direct_monitor_enabled, 4);
        let msd = wire_bits(readback.msd_disabled, 8);
        let verified = air.0 | inst.0 | direct.0 | msd.0;
        let values = air.1 | inst.1 | direct.1 | msd.1;
        Self {
            words: [
                MAGIC.to_le_bytes(),
                VERSION.to_le_bytes(),
                DEFINED.to_le_bytes(),
                [0; 4],
                verified.to_le_bytes(),
                values.to_le_bytes(),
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

    /// Decode the four known observations from a complete v1 reply.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<ControlReadback> {
        let (words, _) = bytes.as_chunks::<4>();
        Self {
            words: *words.first_chunk::<8>()?,
        }
        .fields()
    }

    fn fields(&self) -> Option<ControlReadback> {
        let [magic, version, defined, _, verified, values, _, _] = self.words;
        if !output_header::accepts(
            u32::from_le_bytes(magic),
            u32::from_le_bytes(version),
            u32::from_le_bytes(defined),
            DEFINED,
            EXTENT,
        ) {
            return None;
        }
        let verified = u32::from_le_bytes(verified);
        let values = u32::from_le_bytes(values);
        Some(ControlReadback {
            air_enabled: observation(verified, values, 1),
            inst_enabled: observation(verified, values, 2),
            direct_monitor_enabled: observation(verified, values, 4),
            msd_disabled: observation(verified, values, 8),
        })
    }
}

const _: () = {
    assert!(size_of::<ControlState>() == EXTENT as usize && align_of::<ControlState>() == 4);
    assert!(core::mem::offset_of!(ControlState, words) == 0);
    let wire = ControlState::new(ControlReadback {
        air_enabled: Some(false),
        inst_enabled: None,
        direct_monitor_enabled: None,
        msd_disabled: Some(true),
    });
    let b = wire.as_bytes();
    assert!(b[0] == 0x53 && b[6] == 1 && b[8] == 24 && b[12] == 0);
    assert!(b[16] == 9 && b[20] == 8 && b[24] == 0 && b[28] == 0);
};

#[cfg(kani)]
mod proofs {
    use super::{ControlReadback, ControlState};

    fn word(bytes: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    }

    #[kani::proof]
    fn producer_initializes_the_two_independent_control_masks() {
        let state: ControlReadback = kani::any();
        let wire = ControlState::new(state);
        let bytes = wire.as_bytes();
        assert_eq!(bytes.len(), 32);
        assert_eq!(
            bytes[..16],
            [0x53, 0x52, 0x43, 0x53, 0, 0, 1, 0, 24, 0, 0, 0, 0, 0, 0, 0]
        );
        let verified = word(bytes, 16);
        let values = word(bytes, 20);
        assert_eq!(verified & !15, 0);
        assert_eq!(values & !verified, 0);
        for (flag, observation) in [
            (1, state.air_enabled),
            (2, state.inst_enabled),
            (4, state.direct_monitor_enabled),
            (8, state.msd_disabled),
        ] {
            assert_eq!(verified & flag != 0, observation.is_some());
            assert_eq!(values & flag != 0, observation == Some(true));
        }
        assert_eq!(bytes[24..32], [0; 8]);
        assert_eq!(ControlState::decode(bytes), Some(state));
        kani::cover!(verified == 0 && values == 0);
        kani::cover!(verified == 15 && values == 0);
        kani::cover!(verified == 8 && values == 8);
    }

    #[kani::proof]
    fn reader_ignores_values_without_the_matching_verified_bit() {
        let bytes: [u8; 33] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        let state = ControlState::decode(&bytes[..len]);
        let fits = len >= 32
            && word(&bytes, 0) == 0x5343_5253
            && bytes[6..8] == [1, 0]
            && (24..=32).contains(&word(&bytes, 8));
        assert_eq!(state.is_some(), fits);
        if let Some(state) = state {
            let verified = bytes[16];
            let values = bytes[20];
            for (shift, observation) in [
                (0, state.air_enabled),
                (1, state.inst_enabled),
                (2, state.direct_monitor_enabled),
                (3, state.msd_disabled),
            ] {
                assert_eq!(observation.is_some(), ((verified >> shift) & 1) != 0);
                assert_eq!(
                    observation == Some(true),
                    ((values & verified) >> shift) & 1 != 0
                );
            }
            kani::cover!(len == 33 && word(&bytes, 8) == 32 && bytes[4] != 0 && bytes[31] != 0);
            kani::cover!(verified == 0 && values == 0xff && state.msd_disabled.is_none());
            kani::cover!(verified == 8 && values == 0 && state.msd_disabled == Some(false));
        }
        kani::cover!(len == 33 && word(&bytes, 8) == 33 && state.is_none());
    }
}

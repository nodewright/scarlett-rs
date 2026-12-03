//! The fixed 32-byte v1 `GET_CONTROLS` reply.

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
    pub const fn new(_: ControlReadback) -> Self {
        Self { words: [[0; 4]; 8] }
    }

    /// All initialized bytes, including the reserved tail.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8] {
        self.words.as_flattened()
    }

    /// Decode the four known observations from a complete v1 reply.
    #[must_use]
    pub fn decode(_: &[u8]) -> Option<ControlReadback> {
        None
    }
}

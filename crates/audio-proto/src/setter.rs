//! Fixed v1 control and stream-tuning inputs.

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

/// A v1 `IOC_SET_CONTROL` payload.
#[repr(C, align(4))]
pub struct ControlCmd {
    words: [[u8; 4]; 4],
}

impl ControlCmd {
    /// Encode a request for one ordinary control.
    #[must_use]
    pub fn new(_: Control, _: bool) -> Self {
        Self { words: [[0; 4]; 4] }
    }

    /// The initialized 16-byte request.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        self.words.as_flattened()
    }

    /// Validate the complete input before returning an operation.
    #[must_use]
    pub fn decode(_: &[u8]) -> Option<(Control, bool)> {
        None
    }
}

/// A v1 `IOC_SET_STREAM_TUNING` payload.
#[repr(C, align(4))]
pub struct StreamTuning {
    words: [[u8; 4]; 4],
}

impl StreamTuning {
    /// Encode a supported pair of microframes per URB and URBs per direction.
    #[must_use]
    pub fn new(_: u32, _: u32) -> Option<Self> {
        None
    }

    /// The initialized 16-byte request.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        self.words.as_flattened()
    }

    /// Return the validated packing and per-direction queue depth.
    #[must_use]
    pub fn decode(_: &[u8]) -> Option<(u32, u32)> {
        None
    }
}

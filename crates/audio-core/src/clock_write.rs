/// Setup and data stages of a UAC2 sampling-frequency `CUR` write.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClockFrequencyWrite {
    /// Eight-byte class/interface OUT setup packet.
    pub setup: [u8; 8],
    /// Four-byte little-endian frequency in hertz.
    pub data: [u8; 4],
}

/// Encode a supported rate for a resolved Solo clock source.
#[must_use]
pub fn clock_frequency_write(
    _control_interface: u8,
    _clock_source: u8,
    _source_controls: u8,
    _rate_hz: u32,
) -> Option<ClockFrequencyWrite> {
    None
}

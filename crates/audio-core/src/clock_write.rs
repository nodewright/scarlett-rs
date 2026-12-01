use crate::solo_rate::solo_rate_supported;
#[cfg(creusot)]
use creusot_std::prelude::{DeepModel, PartialEq, ensures};

/// Setup and data stages of a UAC2 sampling-frequency `CUR` write.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(creusot, derive(DeepModel))]
pub struct ClockFrequencyWrite {
    /// Eight-byte class/interface OUT setup packet.
    pub setup: [u8; 8],
    /// Four-byte little-endian frequency in hertz.
    pub data: [u8; 4],
}

/// Encode a supported Solo rate for the resolved source on its `AudioControl`
/// interface. Its sampling-frequency control must advertise read/write access.
/// The caller checks the source's advertised rate range, coordinates any
/// live stream change, and verifies the rate by readback after the transfer.
#[cfg_attr(creusot, ensures((result != None) == (clock_source != 0u8 &&
    (source_controls & 3u8) == 3u8 && (rate_hz@ == 44100 || rate_hz@ == 48000 ||
    rate_hz@ == 88200 || rate_hz@ == 96000 || rate_hz@ == 176400 || rate_hz@ == 192000))))]
#[cfg_attr(creusot, ensures(match result {
    Some(write) => write.setup[0] == 33u8 && write.setup[1] == 1u8 &&
        write.setup[2] == 0u8 && write.setup[3] == 1u8 &&
        write.setup[4] == control_interface && write.setup[5] == clock_source &&
        write.setup[6] == 4u8 && write.setup[7] == 0u8 &&
        write.data[0]@ + 256 * write.data[1]@ + 65536 * write.data[2]@ +
            16777216 * write.data[3]@ == rate_hz@,
    None => true,
}))]
#[must_use]
pub fn clock_frequency_write(
    control_interface: u8,
    clock_source: u8,
    source_controls: u8,
    rate_hz: u32,
) -> Option<ClockFrequencyWrite> {
    if clock_source == 0 || source_controls & 3 != 3 || !solo_rate_supported(rate_hz) {
        return None;
    }
    // Base-256 digits keep the wire order explicit in the executable proof.
    #[expect(clippy::cast_possible_truncation, reason = "each digit is at most 255")]
    let data = [
        (rate_hz % 256) as u8,
        ((rate_hz / 256) % 256) as u8,
        ((rate_hz / 65_536) % 256) as u8,
        (rate_hz / 16_777_216) as u8,
    ];
    Some(ClockFrequencyWrite {
        setup: [0x21, 1, 0, 1, control_interface, clock_source, 4, 0],
        data,
    })
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::solo_control::decode_solo_clock_rate;

    #[kani::proof]
    fn clock_write_requires_access_and_roundtrips_the_rate() {
        let interface: u8 = kani::any();
        let source: u8 = kani::any();
        let controls: u8 = kani::any();
        let rate: u32 = kani::any();
        let write = clock_frequency_write(interface, source, controls, rate);
        let writable = controls & 1 != 0 && controls & 2 != 0;
        let supported = matches!(rate, 44_100 | 48_000 | 88_200 | 96_000 | 176_400 | 192_000);
        kani::assert(
            write.is_some() == (source != 0 && writable && supported),
            "encode only a supported rate for a readable and writable nonzero source",
        );
        if let Some(write) = write {
            let [kind, request, v0, v1, i0, i1, n0, n1] = write.setup;
            kani::assert(
                kind == 0x21
                    && request == 1
                    && u16::from_le_bytes([v0, v1]) == 0x100
                    && u16::from_le_bytes([i0, i1])
                        == (u16::from(source) << 8 | u16::from(interface))
                    && u16::from_le_bytes([n0, n1]) == 4,
                "write exactly one frequency to this entity and interface",
            );
            kani::assert(
                u32::from_le_bytes(write.data) == rate
                    && decode_solo_clock_rate(&write.data) == Some(rate),
                "wire data roundtrips the requested hertz",
            );
            kani::cover!(rate == 192_000 && interface != 0 && controls == 3);
        } else {
            kani::cover!(source != 0 && supported && controls == 1);
            kani::cover!(source != 0 && supported && controls == 2);
        }
    }
}

use audio_core::solo_control::{clock_frequency_request, decode_solo_clock_rate};

#[test]
fn clock_read_addresses_the_source_on_its_control_interface() {
    // Cached Solo configuration: interface 0, selector 0x28, source 0x29.
    assert_eq!(
        clock_frequency_request(0, 0x29),
        Some([0xa1, 1, 0, 1, 0, 0x29, 4, 0]),
        "exact UAC2 sampling-frequency read setup"
    );
    assert_eq!(
        clock_frequency_request(3, 0x52),
        Some([0xa1, 1, 0, 1, 3, 0x52, 4, 0])
    );
    assert_eq!(clock_frequency_request(3, 0), None);
}

#[test]
fn clock_readback_requires_one_complete_supported_frequency() {
    for (wire, hz) in [
        ([0x44, 0xac, 0, 0], 44_100),
        ([0x80, 0xbb, 0, 0], 48_000),
        ([0x88, 0x58, 1, 0], 88_200),
        ([0x00, 0x77, 1, 0], 96_000),
        ([0x10, 0xb1, 2, 0], 176_400),
        ([0x00, 0xee, 2, 0], 192_000),
    ] {
        assert_eq!(
            decode_solo_clock_rate(&wire),
            Some(hz),
            "matching Solo clock frequency in hertz"
        );
        assert_eq!(decode_solo_clock_rate(&wire[..3]), None);
        assert_eq!(
            decode_solo_clock_rate(&[wire[0], wire[1], wire[2], 0, 0]),
            None
        );
    }
    for hz in [0u32, 44_099, 48_001, 64_000, u32::MAX] {
        assert_eq!(decode_solo_clock_rate(&hz.to_le_bytes()), None);
    }
}

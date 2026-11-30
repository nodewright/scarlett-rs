use audio_core::solo_control::{clock_validity_request, decode_clock_validity};

#[test]
fn clock_validity_read_requires_the_sources_own_readable_control() {
    // From the 0645 fixture: AudioControl interface 0, source 0x29,
    // bmControls 0x07 (frequency read/write, validity read).
    let config = include_bytes!("fixtures/solo-0645-config.bin");
    let source = &config[35..43];
    assert_eq!(
        clock_validity_request(config[19], source[3], source[5]),
        Some([0xa1, 1, 0, 2, 0, 0x29, 1, 0]),
        "read the advertised Solo clock validity control"
    );
    for flags in [0, 0x03, 0x08, 0xf3] {
        assert_eq!(clock_validity_request(3, 0x52, flags), None);
    }
    assert_eq!(clock_validity_request(3, 0, 4), None);
    assert_eq!(
        clock_validity_request(3, 0x52, 4),
        Some([0xa1, 1, 0, 2, 3, 0x52, 1, 0])
    );
}

#[test]
fn clock_validity_readback_distinguishes_invalid_from_missing() {
    assert_eq!(
        decode_clock_validity(&[0]),
        Some(false),
        "a complete zero byte reports an invalid clock"
    );
    for nonzero in [1, 2, 0x80, 0xff] {
        assert_eq!(decode_clock_validity(&[nonzero]), Some(true));
    }
    for malformed in [&[][..], &[0, 0], &[1, 0], &[0x80, 0xbb, 0, 0]] {
        assert_eq!(decode_clock_validity(malformed), None);
    }
}

use audio_proto::telemetry_read::StableTelemetry;

fn v1() -> [u8; 4097] {
    let mut b = [0; 4097];
    b[..4].copy_from_slice(b"SRCS");
    b[4..8].copy_from_slice(&0x0001_0000_u32.to_le_bytes());
    b[8..12].copy_from_slice(&272_u32.to_le_bytes());
    b
}

#[test]
fn counters_retain_both_words_in_each_direction() {
    let mut b = v1();
    b[36..40].copy_from_slice(&0x180f_u32.to_le_bytes());
    let counts = [
        0x1122_3344_5566_7788_u64,
        0xff00_ff00_f0f0_f0f0,
        1 << 32,
        u64::MAX - 1,
        1 << 63,
        0x8000_0000_0000_0001,
    ];
    for (at, count) in [40, 48, 56, 64, 256, 264].into_iter().zip(counts) {
        b[at..at + 8].copy_from_slice(&count.to_le_bytes());
    }
    let view = StableTelemetry::from_copy(0, &b, 0).unwrap();
    let capture = view.capture_counts();
    let playback = view.playback_counts();
    assert_eq!(
        [
            capture.completed_urbs,
            playback.completed_urbs,
            capture.epoch_xruns,
            playback.epoch_xruns,
            capture.lifetime_xruns,
            playback.lifetime_xruns,
        ],
        counts.map(Some)
    );
}

#[test]
fn v1_extent_header_and_generation_are_independent_requirements() {
    let mut b = v1();
    for len in [0, 271, 272, 4095, 4096, 4097] {
        assert_eq!(
            StableTelemetry::from_copy(0, &b[..len], 0).is_some(),
            len >= 4096
        );
    }
    for defined in [0_u32, 271, 272, 273, 4095, 4096, 4097, u32::MAX] {
        b[8..12].copy_from_slice(&defined.to_le_bytes());
        assert_eq!(
            StableTelemetry::from_copy(0, &b, 0).is_some(),
            (272..=4096).contains(&defined)
        );
    }
    for (offset, value) in [(0, 0), (6, 2), (7, 1)] {
        let mut bad = v1();
        bad[offset] = value;
        assert!(StableTelemetry::from_copy(0, &bad, 0).is_none());
    }
    let mut b = v1();
    for (before, copied, after, accept) in [
        (0, 0_u64, 0, true),
        (2, 0, 2, false),
        (0, 2, 2, false),
        (2, 2, 0, false),
        (1, 1, 1, false),
        (u64::MAX, u64::MAX, u64::MAX, false),
        (u64::MAX - 1, u64::MAX - 1, u64::MAX - 1, true),
    ] {
        b[16..24].copy_from_slice(&copied.to_le_bytes());
        assert_eq!(
            StableTelemetry::from_copy(before, &b, after).is_some(),
            accept
        );
    }
}

#[test]
fn append_only_minor_and_unknown_bits_do_not_supply_missing_jitter() {
    let mut b = v1();
    b[4..6].copy_from_slice(&65535_u16.to_le_bytes());
    b[8..12].copy_from_slice(&4096_u32.to_le_bytes());
    b[12..16].fill(0xff);
    b[32..36].copy_from_slice(&0x7654_3210_u32.to_le_bytes());
    b[36..40].copy_from_slice(&0xffff_ffdf_u32.to_le_bytes());
    b[104..232].fill(0x5a);
    b[272..].fill(0xa5);

    let view = StableTelemetry::from_copy(0, &b, 0).unwrap();
    assert_eq!(view.driver_state_code(), 0x7654_3210);
    assert_eq!(view.rx_jitter_counts(), None);
    b[36] |= 32;
    b[104..232].fill(0);
    assert_eq!(
        StableTelemetry::from_copy(0, &b, 0)
            .unwrap()
            .rx_jitter_counts(),
        Some([0; 16])
    );
    let expected = core::array::from_fn(|i| (i as u64 + 1) * 0x0102_0304_0506_0708);
    for (i, n) in expected.iter().enumerate() {
        b[104 + 8 * i..112 + 8 * i].copy_from_slice(&n.to_le_bytes());
    }
    assert_eq!(
        StableTelemetry::from_copy(0, &b, 0)
            .unwrap()
            .rx_jitter_counts(),
        Some(expected)
    );
}

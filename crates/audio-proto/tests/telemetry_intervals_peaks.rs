use audio_proto::telemetry_page::RxIntervals;
use audio_proto::telemetry_read::StableTelemetry;

fn page() -> [u8; 4096] {
    let mut b = [0; 4096];
    b[..4].copy_from_slice(b"SRCS");
    b[6] = 1;
    b[8..12].copy_from_slice(&272_u32.to_le_bytes());
    b
}

#[test]
fn interval_validity_is_independent_of_jitter_and_preserves_four_wide_values() {
    let mut b = page();
    let intervals = RxIntervals {
        last: 0x1122_3344_5566_7788,
        min: 1 << 32,
        max: u64::MAX,
        mean: 0x0102_0304_0506_0708,
    };
    for (offset, ns) in [
        (72, intervals.last),
        (80, intervals.min),
        (88, intervals.max),
        (96, intervals.mean),
    ] {
        b[offset..offset + 8].copy_from_slice(&ns.to_le_bytes());
    }
    b[36..40].copy_from_slice(&0xffff_ffef_u32.to_le_bytes());
    assert_eq!(
        StableTelemetry::from_copy(0, &b, 0).unwrap().rx_intervals(),
        None
    );
    b[36..40].copy_from_slice(&16_u32.to_le_bytes());
    let view = StableTelemetry::from_copy(0, &b, 0).unwrap();
    assert_eq!(
        view.rx_intervals(),
        Some(intervals),
        "bit 4 admits the entire u64 interval group without jitter"
    );
    assert_eq!(view.rx_jitter_counts(), None);
}

#[test]
fn q31_peaks_preserve_valid_silence_and_ignore_invalid_siblings() {
    let mut b = page();
    b[244..248].copy_from_slice(&0x3456_789a_u32.to_le_bytes());
    b[36..40].copy_from_slice(&0xffff_fdff_u32.to_le_bytes());
    assert_eq!(
        StableTelemetry::from_copy(0, &b, 0)
            .unwrap()
            .input_peaks_q31(),
        [None, Some(0)],
        "input 2 can report silence without a valid input 1 peak"
    );
    b[36..40].copy_from_slice(&0x600_u32.to_le_bytes());
    b[248..252].copy_from_slice(&i32::MIN.to_le_bytes());
    assert_eq!(
        StableTelemetry::from_copy(0, &b, 0)
            .unwrap()
            .input_peaks_q31(),
        [Some(0x3456_789a), None]
    );
    b[244..248].copy_from_slice(&(-1_i32).to_le_bytes());
    b[248..252].copy_from_slice(&i32::MAX.to_le_bytes());
    assert_eq!(
        StableTelemetry::from_copy(0, &b, 0)
            .unwrap()
            .input_peaks_q31(),
        [None, Some(i32::MAX as u32)]
    );
}

use audio_proto::telemetry_page::{DriverState, RxIntervals, TelemetryMetrics, TelemetryPage};

#[test]
fn all_metrics_use_their_own_offsets_and_are_cleared_on_reuse() {
    let metrics = TelemetryMetrics {
        rx_urbs: Some(40),
        tx_urbs: Some(48),
        capture_xruns: Some(56),
        playback_xruns: Some(64),
        intervals: Some(RxIntervals {
            last: 72,
            min: 70,
            max: 88,
            mean: 75,
        }),
        jitter: Some(core::array::from_fn(|i| (104 + i * 8) as u64)),
        drift_millippm: Some(-232),
        nominal_q16_16: Some(236),
        measured_q16_16: Some(240),
        peaks: [Some(244), Some(248)],
        lifetime_capture_xruns: Some(u64::MAX - 1),
        lifetime_playback_xruns: Some(u64::MAX),
    };
    let mut page = TelemetryPage { bytes: [0; 4096] };
    assert!(page.encode(u64::MAX - 1, 0, DriverState::Running, &metrics));
    let b = &page.bytes;
    assert_eq!(b[16..24], (u64::MAX - 1).to_le_bytes());
    assert_eq!(b[36..40], 0x1fff_u32.to_le_bytes());
    for (offset, value) in [
        (40, 40_u64),
        (48, 48),
        (56, 56),
        (64, 64),
        (72, 72),
        (80, 70),
        (88, 88),
        (96, 75),
        (256, u64::MAX - 1),
        (264, u64::MAX),
    ] {
        assert_eq!(b[offset..offset + 8], value.to_le_bytes());
    }
    for offset in (104..232).step_by(8) {
        assert_eq!(b[offset..offset + 8], (offset as u64).to_le_bytes());
    }
    for (offset, value) in [
        (232, -232_i32),
        (236, 236),
        (240, 240),
        (244, 244),
        (248, 248),
        (252, 0),
    ] {
        assert_eq!(b[offset..offset + 4], value.to_le_bytes());
    }
    assert!(page.encode(4, 1, DriverState::Detached, &TelemetryMetrics::default()));
    assert_eq!(page.bytes[24..32], 1_u64.to_le_bytes());
    assert!(page.bytes[32..].iter().all(|&b| b == 0));
}

#[test]
fn lifecycle_codes_match_the_published_table() {
    use DriverState::{
        Detached, Disconnecting, Faulted, Idle, Prepared, Probing, Recovering, Running, Stopping,
        Suspended, Suspending,
    };
    let states = [
        Detached,
        Probing,
        Idle,
        Prepared,
        Running,
        Suspending,
        Recovering,
        Faulted,
        Stopping,
        Suspended,
        Disconnecting,
    ];
    let mut page = TelemetryPage { bytes: [0; 4096] };
    for (code, state) in (0_u32..).zip(states) {
        assert!(page.encode(0, 0, state, &TelemetryMetrics::default()));
        assert_eq!(page.bytes[32..36], code.to_le_bytes());
    }
}

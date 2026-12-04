use audio_proto::telemetry_page::{DriverState, RxIntervals, TelemetryMetrics, TelemetryPage};
use audio_proto::telemetry_read::{ClockReadings, StableTelemetry, StreamCounts};

#[test]
fn v1_reader_recovers_the_published_epoch_state_and_available_histogram() {
    let mut page = TelemetryPage {
        bytes: [0xa5; 4096],
    };
    let counts = core::array::from_fn(|i| (1_u64 << 32) + i as u64);
    for (generation, epoch, state, code, jitter) in [
        (2, 0, DriverState::Running, 4, Some(counts)),
        (4, 1, DriverState::Idle, 2, Some([0; 16])),
        (6, 1, DriverState::Detached, 0, None),
    ] {
        let metrics = TelemetryMetrics {
            jitter,
            ..Default::default()
        };
        assert!(page.encode(generation, epoch, state, &metrics));
        let view = StableTelemetry::from_copy(generation, &page.bytes, generation).unwrap();
        assert_eq!(view.generation(), generation);
        assert_eq!(view.reset_epoch(), epoch);
        assert_eq!(view.driver_state_code(), code);
        assert_eq!(view.rx_jitter_counts(), jitter);
        assert!(StableTelemetry::from_copy(generation - 2, &page.bytes, generation - 2).is_none());
    }
}

#[test]
fn counters_and_clock_round_trip_across_page_reuse() {
    let mut page = TelemetryPage { bytes: [0; 4096] };
    let running = TelemetryMetrics {
        rx_urbs: Some(1 << 40),
        capture_xruns: Some(7),
        lifetime_capture_xruns: Some(19),
        lifetime_playback_xruns: Some(u64::MAX),
        drift_millippm: Some(-1001),
        nominal_q16_16: Some(0x0006_0000),
        ..Default::default()
    };
    let after_reset = TelemetryMetrics {
        tx_urbs: Some(0),
        playback_xruns: Some(0),
        lifetime_playback_xruns: Some(u64::MAX),
        measured_q16_16: Some(0x0005_ffff),
        ..Default::default()
    };
    for (generation, epoch, metrics) in [(2, 0, running), (4, 1, after_reset)] {
        assert!(page.encode(generation, epoch, DriverState::Running, &metrics));
        let view = StableTelemetry::from_copy(generation, &page.bytes, generation).unwrap();
        assert_eq!(view.reset_epoch(), epoch);
        assert_eq!(
            view.capture_counts(),
            StreamCounts {
                completed_urbs: metrics.rx_urbs,
                epoch_xruns: metrics.capture_xruns,
                lifetime_xruns: metrics.lifetime_capture_xruns,
            }
        );
        assert_eq!(
            view.playback_counts(),
            StreamCounts {
                completed_urbs: metrics.tx_urbs,
                epoch_xruns: metrics.playback_xruns,
                lifetime_xruns: metrics.lifetime_playback_xruns,
            }
        );
        assert_eq!(
            view.clock_readings(),
            ClockReadings {
                drift_millippm: metrics.drift_millippm,
                nominal_q16_16: metrics.nominal_q16_16,
                measured_q16_16: metrics.measured_q16_16,
            }
        );
    }
}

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
fn interval_and_peak_readings_follow_the_encoded_publication_window() {
    let mut page = TelemetryPage {
        bytes: [0xa5; 4096],
    };
    let zero = RxIntervals {
        last: 0,
        min: 0,
        max: 0,
        mean: 0,
    };
    for (generation, intervals, peaks, expected_peaks) in [
        (
            2,
            Some(zero),
            [Some(u32::MAX), None],
            [Some(i32::MAX as u32), None],
        ),
        (4, None, [None, Some(0)], [None, Some(0)]),
    ] {
        let metrics = TelemetryMetrics {
            intervals,
            peaks,
            ..Default::default()
        };
        assert!(page.encode(generation, 1, DriverState::Running, &metrics));
        let view = StableTelemetry::from_copy(generation, &page.bytes, generation).unwrap();
        assert_eq!(view.rx_intervals(), intervals);
        assert_eq!(view.input_peaks_q31(), expected_peaks);
    }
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

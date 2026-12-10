#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp
)]
//! Edge-case, multi-rate, noise/aperiodic rejection, and preset boundary tests for `tuner-dsp`.

use core::f64::consts::TAU;
use tuner_dsp::{
    ConfigError, RING_CAPACITY, TunerConfig, TunerEngine, TuningPreset, note_name_and_octave,
};

fn sine_block(freq_hz: f64, sr: u32, len: usize, phase: &mut f64, amp: f64) -> Vec<f32> {
    let step = TAU * freq_hz / f64::from(sr);
    let mut out = Vec::with_capacity(len);
    for _ in 0..len {
        out.push((amp * phase.sin()) as f32);
        *phase = (*phase + step).rem_euclid(TAU);
    }
    out
}

#[test]
fn config_errors_and_preset_tables_are_consistent() {
    let bad_sr_low = TunerEngine::new(TunerConfig {
        sample_rate_hz: 8_000,
        ..TunerConfig::default()
    })
    .unwrap_err();
    assert_eq!(bad_sr_low, ConfigError::InvalidSampleRate);
    assert!(bad_sr_low.to_string().contains("22050..=96000"));

    let bad_sr_high = TunerEngine::new(TunerConfig {
        sample_rate_hz: 192_000,
        ..TunerConfig::default()
    })
    .unwrap_err();
    assert_eq!(bad_sr_high, ConfigError::InvalidSampleRate);

    for bad_a4 in [350.0, 520.0, f64::INFINITY] {
        let err = TunerEngine::new(TunerConfig {
            a4_hz: bad_a4,
            ..TunerConfig::default()
        })
        .unwrap_err();
        assert_eq!(err, ConfigError::InvalidReferencePitch);
        assert!(err.to_string().contains("A4 reference pitch"));
    }

    for bad_rms in [0.0_f32, -0.01, 0.75, f32::NAN] {
        let err = TunerEngine::new(TunerConfig {
            rms_threshold: bad_rms,
            ..TunerConfig::default()
        })
        .unwrap_err();
        assert_eq!(err, ConfigError::InvalidRmsThreshold);
        assert!(err.to_string().contains("RMS threshold"));
    }

    let mut engine = TunerEngine::new(TunerConfig::default()).expect("default config valid");
    assert_eq!(
        engine.set_a4_hz(200.0).unwrap_err(),
        ConfigError::InvalidReferencePitch
    );
    assert_eq!(engine.config().a4_hz, 440.0);

    for preset in TuningPreset::ALL {
        assert_ne!(preset.name(), "");
        let strings = preset.strings_midi();
        assert!(strings.len() == 4 || strings.len() == 6);
        for pair in strings.windows(2) {
            assert!(pair[0] < pair[1]);
        }
    }

    assert_eq!(note_name_and_octave(0), ("C", -1));
    assert_eq!(note_name_and_octave(69), ("A", 4));
    assert_eq!(note_name_and_octave(127), ("G", 9));
}

#[test]
fn empty_oversized_aperiodic_and_step_down_transitions_behave_safely() {
    let mut engine = TunerEngine::new(TunerConfig::default()).expect("valid default");
    assert!(engine.push_block(&[]).is_none());
    assert!(!engine.is_locked());

    // Single oversized buffer (>= RING_CAPACITY) saturates ring and acquires immediately.
    let mut phase = 0.0;
    let big = sine_block(110.0, 48_000, RING_CAPACITY + 256, &mut phase, 0.3);
    let initial = engine
        .push_block(&big)
        .expect("oversized block covers full window");
    assert!((initial.frequency_hz - 110.0).abs() < 0.01);
    assert!(!initial.fast_path);

    // Next block of A2 uses the fast path.
    let fast_a2 = sine_block(110.0, 48_000, 128, &mut phase, 0.3);
    let tracked = engine.push_block(&fast_a2).expect("fast path continues");
    assert!(tracked.fast_path);

    // Step DOWN from A2 (fast range) to E1 (41.203 Hz, outside fast range):
    // fast tier misses/expires and full window reacquires E1 cleanly.
    let e1_hz = 440.0 * ((28.0_f64 - 69.0) / 12.0).exp2();
    let mut saw_full_e1 = None;
    for _ in 0..24 {
        let block = sine_block(e1_hz, 48_000, 128, &mut phase, 0.3);
        if let Some(r) = engine.push_block(&block)
            && !r.fast_path
            && (1200.0 * (r.frequency_hz / e1_hz).log2()).abs() <= 0.1
        {
            saw_full_e1 = Some(r);
        }
    }
    assert!(
        saw_full_e1.is_some(),
        "step down to E1 must fall back to full window"
    );

    // Broadband aperiodic pseudo-noise exceeds RMS threshold but has no periodic dip.
    let mut lcg: u32 = 0x1234_5678;
    let mut noise = [0.0_f32; RING_CAPACITY];
    for sample in &mut noise {
        lcg = lcg.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let centered = ((lcg >> 16) as f32 / 32768.0) - 1.0;
        *sample = 0.25 * centered;
    }
    assert!(engine.push_block(&noise).is_none());
    assert!(!engine.is_locked());
}

#[test]
fn supports_44k1_and_96k_sample_rates() {
    for sr in [44_100_u32, 96_000] {
        let mut engine = TunerEngine::new(TunerConfig {
            sample_rate_hz: sr,
            ..TunerConfig::default()
        })
        .expect("supported sample rate");
        let mut phase = 0.0;
        let target_hz = 329.627_556_912_869_9; // E4
        let block = sine_block(target_hz, sr, RING_CAPACITY, &mut phase, 0.35);
        let reading = engine
            .push_block(&block)
            .unwrap_or_else(|| panic!("expected E4 lock at {sr} Hz"));
        let err_cents = 1200.0 * (reading.frequency_hz / target_hz).log2();
        assert!(
            err_cents.abs() <= 0.1,
            "E4 at {sr} Hz error {err_cents:+.4} cents exceeded +/-0.1 cent"
        );
    }
}

#[test]
fn report_synthetic_accuracy_and_timing() {
    let mut engine = TunerEngine::new(TunerConfig::default()).expect("default valid");
    let notes = [28_u8, 40, 52, 64, 76, 88];
    let mut max_pure_cents = 0.0_f64;
    let mut max_harm_cents = 0.0_f64;

    for midi in notes {
        let hz = 440.0 * ((f64::from(midi) - 69.0) / 12.0).exp2();
        engine.reset();
        let mut phase = 0.0;
        let mut pure_last = None;
        for _ in 0..24 {
            let block = sine_block(hz, 48_000, 128, &mut phase, 0.35);
            pure_last = engine.push_block(&block);
        }
        let pure_err = (1200.0 * (pure_last.expect("pure lock").frequency_hz / hz).log2()).abs();
        max_pure_cents = max_pure_cents.max(pure_err);

        engine.reset();
        let mut phase_h = 0.0_f64;
        let step = TAU * hz / 48_000.0;
        let mut harm_last = None;
        for _ in 0..24 {
            let mut block = Vec::with_capacity(128);
            for _ in 0..128 {
                let s = 0.50
                    * (0.50 * phase_h.sin()
                        + 0.25 * (2.0 * phase_h + 0.3).sin()
                        + 0.15 * (3.0 * phase_h - 0.5).sin()
                        + 0.10 * (4.0 * phase_h + 0.9).sin());
                block.push(s as f32);
                phase_h = (phase_h + step).rem_euclid(TAU);
            }
            harm_last = engine.push_block(&block);
        }
        let harm_err = (1200.0 * (harm_last.expect("harm lock").frequency_hz / hz).log2()).abs();
        max_harm_cents = max_harm_cents.max(harm_err);
    }

    // Measure A2 -> B2 block index + fast/full per-block timing.
    engine.reset();
    let a2_hz = 110.0;
    let b2_hz = 440.0 * ((47.0_f64 - 69.0) / 12.0).exp2();
    let mut phase = 0.0;
    for _ in 0..24 {
        let b = sine_block(a2_hz, 48_000, 128, &mut phase, 0.3);
        let _ = engine.push_block(&b);
    }
    let mut tracked_block = 0_usize;
    for block_idx in 1..=12_usize {
        let b = sine_block(b2_hz, 48_000, 128, &mut phase, 0.3);
        if let Some(r) = engine.push_block(&b)
            && (1200.0 * (r.frequency_hz / b2_hz).log2()).abs() <= 0.1
        {
            tracked_block = block_idx;
            break;
        }
    }
    assert!(tracked_block > 0);
    let tracking_ms = (tracked_block * 128) as f64 * 1000.0 / 48_000.0;

    let b2_block = sine_block(b2_hz, 48_000, 128, &mut phase, 0.3);
    let fast_start = std::time::Instant::now();
    for _ in 0..200 {
        let _ = core::hint::black_box(engine.push_block(&b2_block));
    }
    let fast_us = fast_start.elapsed().as_secs_f64() * 1_000_000.0 / 200.0;

    let e1_hz = 440.0 * ((28.0_f64 - 69.0) / 12.0).exp2();
    let e1_init = sine_block(e1_hz, 48_000, RING_CAPACITY, &mut phase, 0.3);
    let _ = engine.push_block(&e1_init);
    let e1_block = sine_block(e1_hz, 48_000, 128, &mut phase, 0.3);
    let full_start = std::time::Instant::now();
    for _ in 0..50 {
        let _ = core::hint::black_box(engine.push_block(&e1_block));
    }
    let full_us = full_start.elapsed().as_secs_f64() * 1_000_000.0 / 50.0;

    eprintln!(
        "METRIC max_pure_cents={max_pure_cents:.5} max_harm_cents={max_harm_cents:.5} \
         a2_to_b2_block={tracked_block} a2_to_b2_ms={tracking_ms:.3} \
         fast_block_us={fast_us:.2} full_block_us={full_us:.2}"
    );
    assert!(max_pure_cents <= 0.1 && max_harm_cents <= 0.1);
}

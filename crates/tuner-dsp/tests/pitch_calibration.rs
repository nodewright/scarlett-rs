#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp
)]
//! Calibrated pitch accuracy, post-lock tracking, preset, and rejection tests for `tuner-dsp` (`APP-04`).

use core::f64::consts::TAU;
use tuner_dsp::{ConfigError, PitchReading, TunerConfig, TunerEngine, TuningPreset};

const BLOCK_FRAMES: usize = 128;
const SETTLE_BLOCKS: usize = 24;

fn midi_to_hz(midi: u8, a4_hz: f64) -> f64 {
    a4_hz * ((f64::from(midi) - 69.0) / 12.0).exp2()
}

fn cents_error(measured_hz: f64, expected_hz: f64) -> f64 {
    1200.0 * (measured_hz / expected_hz).log2()
}

fn generate_tone(
    freq_hz: f64,
    sample_rate_hz: u32,
    samples: usize,
    phase: &mut f64,
    four_harmonic: bool,
) -> Vec<f32> {
    let phase_step = TAU * freq_hz / f64::from(sample_rate_hz);
    let mut out = Vec::with_capacity(samples);
    for _ in 0..samples {
        let p = *phase;
        let sample = if four_harmonic {
            0.50 * (0.50 * p.sin()
                + 0.25 * (2.0 * p + 0.3).sin()
                + 0.15 * (3.0 * p - 0.5).sin()
                + 0.10 * (4.0 * p + 0.9).sin())
        } else {
            0.35 * p.sin()
        };
        out.push(sample as f32);
        *phase = (*phase + phase_step).rem_euclid(TAU);
    }
    out
}

fn feed_settled(
    engine: &mut TunerEngine,
    freq_hz: f64,
    four_harmonic: bool,
    blocks: usize,
) -> Option<PitchReading> {
    let sr = engine.config().sample_rate_hz;
    let mut phase = 0.0;
    let mut last = None;
    for _ in 0..blocks {
        let block = generate_tone(freq_hz, sr, BLOCK_FRAMES, &mut phase, four_harmonic);
        last = engine.push_block(&block);
    }
    last
}

fn assert_steady_accuracy(
    engine: &mut TunerEngine,
    label: &str,
    freq_hz: f64,
    four_harmonic: bool,
) {
    engine.reset();
    let reading =
        feed_settled(engine, freq_hz, four_harmonic, SETTLE_BLOCKS).unwrap_or_else(|| {
            panic!("expected calibrated pitch reading for {label} ({freq_hz:.3} Hz), got None")
        });
    let err = cents_error(reading.frequency_hz, freq_hz);
    assert!(
        err.abs() <= 0.1,
        "{label} ({freq_hz:.3} Hz, 4-harm={four_harmonic}): error {err:+.4} cents (measured {:.4} Hz) exceeded +/-0.1 cent",
        reading.frequency_hz
    );
}

fn verify_e1_to_e6_sweep(engine: &mut TunerEngine) {
    let calibration_notes = [
        ("E1", 28_u8),
        ("A1", 33),
        ("E2", 40),
        ("A2", 45),
        ("D3", 50),
        ("G3", 55),
        ("B3", 59),
        ("E4", 64),
        ("A4", 69),
        ("E5", 76),
        ("E6", 88),
    ];

    for (name, midi) in calibration_notes {
        let target_hz = midi_to_hz(midi, 440.0);
        assert_steady_accuracy(engine, name, target_hz, false);
        assert_steady_accuracy(engine, name, target_hz, true);
    }

    let off_grid = [
        (
            "E2 +17.3c",
            midi_to_hz(40, 440.0) * (17.3_f64 / 1200.0).exp2(),
        ),
        (
            "G3 -23.7c",
            midi_to_hz(55, 440.0) * (-23.7_f64 / 1200.0).exp2(),
        ),
    ];
    for (label, freq_hz) in off_grid {
        assert_steady_accuracy(engine, label, freq_hz, true);
    }
}

fn verify_a2_to_b2_post_lock_tracking(engine: &mut TunerEngine) {
    engine.reset();
    let sr = engine.config().sample_rate_hz;
    let a2_hz = midi_to_hz(45, 440.0);
    let b2_hz = midi_to_hz(47, 440.0);
    let mut phase = 0.0;

    let mut settled = None;
    for _ in 0..SETTLE_BLOCKS {
        let block = generate_tone(a2_hz, sr, BLOCK_FRAMES, &mut phase, true);
        settled = engine.push_block(&block);
    }
    let initial = settled.expect("expected initial lock on A2 before step transition");
    assert!(cents_error(initial.frequency_hz, a2_hz).abs() <= 0.1);
    assert!(engine.is_locked());

    let mut locked_block = None;
    let mut locked_reading = None;
    for block_idx in 1..=12_usize {
        let block = generate_tone(b2_hz, sr, BLOCK_FRAMES, &mut phase, true);
        if let Some(reading) = engine.push_block(&block)
            && cents_error(reading.frequency_hz, b2_hz).abs() <= 0.1
        {
            locked_block = Some(block_idx);
            locked_reading = Some(reading);
            break;
        }
    }

    let block_num = locked_block.expect("A2 -> B2 transition failed to track within 12 blocks");
    let tracking_ms = (block_num * BLOCK_FRAMES) as f64 * 1000.0 / f64::from(sr);
    let tracked = locked_reading.expect("locked reading present");
    assert!(
        tracking_ms < 15.0,
        "A2 -> B2 post-lock tracking took {tracking_ms:.2} ms (block {block_num}), expected < 15 ms"
    );
    assert!(
        tracked.fast_path,
        "expected fast post-lock tier on block {block_num} for A2 -> B2 step"
    );
}

fn verify_a4_reference_and_presets(engine: &mut TunerEngine) {
    for ref_hz in [432.0, 440.0, 444.0] {
        engine.set_a4_hz(ref_hz).expect("valid A4 calibration");
        engine.reset();
        let reading = feed_settled(engine, ref_hz, false, SETTLE_BLOCKS)
            .expect("expected A4 calibration reading");
        assert_eq!(reading.midi_note, 69);
        assert_eq!(reading.note_name, "A");
        assert_eq!(reading.octave, 4);
        assert!(reading.cents.abs() <= 0.1);
    }

    engine.set_a4_hz(440.0).expect("restore 440 Hz");
    for preset in TuningPreset::ALL {
        engine.set_preset(preset);
        engine.reset();
        let lowest_midi = preset.strings_midi()[0];
        let expected_string_num =
            u8::try_from(preset.strings_midi().len()).expect("string count fits u8");
        let target_hz = midi_to_hz(lowest_midi, 440.0);
        let reading = feed_settled(engine, target_hz, true, SETTLE_BLOCKS)
            .unwrap_or_else(|| panic!("expected reading for {} lowest string", preset.name()));
        assert!(cents_error(reading.frequency_hz, target_hz).abs() <= 0.1);
        assert_eq!(reading.string_match.target_midi, lowest_midi);
        assert_eq!(reading.string_match.string_number, expected_string_num);
        assert!(reading.string_match.cents_from_string.abs() <= 0.1);
    }
}

fn verify_silence_dc_and_non_finite_rejection(engine: &mut TunerEngine) {
    engine.set_preset(TuningPreset::StandardE);
    engine.reset();
    let a4 = feed_settled(engine, 440.0, false, SETTLE_BLOCKS).expect("initial A4 lock");
    assert!(cents_error(a4.frequency_hz, 440.0).abs() <= 0.1);

    let silence = [0.0_f32; BLOCK_FRAMES];
    let mut after_silence = None;
    for _ in 0..SETTLE_BLOCKS {
        after_silence = engine.push_block(&silence);
    }
    assert!(
        after_silence.is_none(),
        "expected None for sustained silence"
    );
    assert!(!engine.is_locked());

    let dc_only = [0.45_f32; BLOCK_FRAMES];
    let mut after_dc = None;
    for _ in 0..SETTLE_BLOCKS {
        after_dc = engine.push_block(&dc_only);
    }
    assert!(after_dc.is_none(), "expected None for sustained DC offset");
    assert!(!engine.is_locked());

    assert!(feed_settled(engine, 329.627_56, true, SETTLE_BLOCKS).is_some());
    assert!(engine.is_locked());

    let mut nan_block = [0.1_f32; BLOCK_FRAMES];
    nan_block[17] = f32::NAN;
    assert!(engine.push_block(&nan_block).is_none());
    assert!(!engine.is_locked());

    assert!(feed_settled(engine, 329.627_56, false, SETTLE_BLOCKS).is_some());
    let mut inf_block = [0.1_f32; BLOCK_FRAMES];
    inf_block[3] = f32::INFINITY;
    assert!(engine.push_block(&inf_block).is_none());
    assert!(!engine.is_locked());
}

#[test]
fn calibrated_e1_to_e6_accuracy_and_post_lock_tracking() {
    assert_eq!(
        TunerEngine::new(TunerConfig {
            sample_rate_hz: 0,
            ..TunerConfig::default()
        })
        .unwrap_err(),
        ConfigError::InvalidSampleRate
    );
    assert_eq!(
        TunerEngine::new(TunerConfig {
            a4_hz: f64::NAN,
            ..TunerConfig::default()
        })
        .unwrap_err(),
        ConfigError::InvalidReferencePitch
    );

    let mut engine = TunerEngine::new(TunerConfig::default()).expect("valid default config");
    verify_e1_to_e6_sweep(&mut engine);
    verify_a2_to_b2_post_lock_tracking(&mut engine);
    verify_a4_reference_and_presets(&mut engine);
    verify_silence_dc_and_non_finite_rejection(&mut engine);
}

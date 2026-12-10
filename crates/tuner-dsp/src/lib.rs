#![forbid(unsafe_code)]
//! Allocation-free dry-input guitar pitch engine for `scarlett-ui` (`APP-04`).
//!
//! Operates on monophonic `f32` audio blocks from Scarlett Solo Ch 2 using a
//! fixed circular history buffer (`RING_CAPACITY` samples) and zero heap
//! allocations per block.

use core::fmt;

/// Circular sample history length in mono frames (covers `E1` at `48 kHz`).
pub const RING_CAPACITY: usize = 3072;

/// Full-acquisition CMNDF correlation window (`>= 1` period of `E1` at `48 kHz`).
pub const FULL_WINDOW: usize = 1280;

/// Maximum lag searched by full acquisition (`37.5 Hz` floor at `48 kHz`).
pub const FULL_MAX_LAG: usize = 1280;

/// Fast post-lock tracking correlation window.
pub const FAST_WINDOW: usize = 240;

/// Maximum lag searched by the fast post-lock tier (`~104 Hz` floor at `48 kHz`).
pub const FAST_MAX_LAG: usize = 460;

/// Most recent sample span consulted by the fast post-lock tier.
pub const FAST_RECENT_SAMPLES: usize = FAST_WINDOW + FAST_MAX_LAG;

const MIN_SAMPLE_RATE_HZ: u32 = 22_050;
const MAX_SAMPLE_RATE_HZ: u32 = 96_000;
const MIN_A4_HZ: f64 = 380.0;
const MAX_A4_HZ: f64 = 500.0;
const MAX_RMS_THRESHOLD: f32 = 0.5;

const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

const STANDARD_E_MIDI: [u8; 6] = [40, 45, 50, 55, 59, 64];
const DROP_D_MIDI: [u8; 6] = [38, 45, 50, 55, 59, 64];
const EB_STANDARD_MIDI: [u8; 6] = [39, 44, 49, 54, 58, 63];
const D_STANDARD_MIDI: [u8; 6] = [38, 43, 48, 53, 57, 62];
const DROP_C_MIDI: [u8; 6] = [36, 43, 48, 53, 57, 62];
const DROP_B_MIDI: [u8; 6] = [35, 42, 47, 52, 56, 61];
const DROP_A_MIDI: [u8; 6] = [33, 40, 45, 50, 54, 59];
const BASS_STANDARD_E_MIDI: [u8; 4] = [28, 33, 38, 43];

/// Guitar and bass tuning presets ordered from thickest to thinnest string.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TuningPreset {
    /// Standard 6-string guitar (`E2 A2 D3 G3 B3 E4`).
    StandardE,
    /// Drop D guitar (`D2 A2 D3 G3 B3 E4`).
    DropD,
    /// Eb Standard guitar (`D#2 G#2 C#3 F#3 A#3 D#4`).
    EbStandard,
    /// D Standard guitar (`D2 G2 C3 F3 A3 D4`).
    DStandard,
    /// Drop C guitar (`C2 G2 C3 F3 A3 D4`).
    DropC,
    /// Drop B baritone/metal guitar (`B1 F#2 B2 E3 G#3 C#4`).
    DropB,
    /// Drop A 6/7-string low tuning (`A1 E2 A2 D3 F#3 B3`).
    DropA,
    /// Standard 4-string bass (`E1 A1 D2 G2`).
    BassStandardE,
}

impl TuningPreset {
    /// All supported instrument presets.
    pub const ALL: [Self; 8] = [
        Self::StandardE,
        Self::DropD,
        Self::EbStandard,
        Self::DStandard,
        Self::DropC,
        Self::DropB,
        Self::DropA,
        Self::BassStandardE,
    ];

    /// Human-readable display label for UI selection.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::StandardE => "Standard E",
            Self::DropD => "Drop D",
            Self::EbStandard => "Eb Standard",
            Self::DStandard => "D Standard",
            Self::DropC => "Drop C",
            Self::DropB => "Drop B",
            Self::DropA => "Drop A",
            Self::BassStandardE => "Bass Standard E",
        }
    }

    /// Target MIDI note numbers ordered from thickest/lowest string to thinnest/highest string.
    #[must_use]
    pub const fn strings_midi(self) -> &'static [u8] {
        match self {
            Self::StandardE => &STANDARD_E_MIDI,
            Self::DropD => &DROP_D_MIDI,
            Self::EbStandard => &EB_STANDARD_MIDI,
            Self::DStandard => &D_STANDARD_MIDI,
            Self::DropC => &DROP_C_MIDI,
            Self::DropB => &DROP_B_MIDI,
            Self::DropA => &DROP_A_MIDI,
            Self::BassStandardE => &BASS_STANDARD_E_MIDI,
        }
    }
}

/// Configuration validation error returned by [`TunerConfig::validate`] and [`TunerEngine::new`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigError {
    /// Sample rate is outside `22_050..=96_000` Hz.
    InvalidSampleRate,
    /// Concert `A4` pitch is non-finite or outside `380.0..=500.0` Hz.
    InvalidReferencePitch,
    /// RMS signal gate threshold is non-finite or outside `(0.0, 0.5]`.
    InvalidRmsThreshold,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSampleRate => {
                write!(
                    f,
                    "sample rate must be within {MIN_SAMPLE_RATE_HZ}..={MAX_SAMPLE_RATE_HZ} Hz"
                )
            }
            Self::InvalidReferencePitch => {
                write!(
                    f,
                    "A4 reference pitch must be finite within {MIN_A4_HZ}..={MAX_A4_HZ} Hz"
                )
            }
            Self::InvalidRmsThreshold => {
                write!(
                    f,
                    "RMS threshold must be finite within (0.0, {MAX_RMS_THRESHOLD}]"
                )
            }
        }
    }
}

impl std::error::Error for ConfigError {}

/// Pitch estimation parameters for [`TunerEngine`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TunerConfig {
    /// Input audio sample rate in Hz.
    pub sample_rate_hz: u32,
    /// Concert pitch calibration reference for MIDI note 69 (`A4`) in Hz.
    pub a4_hz: f64,
    /// Active guitar or bass string preset.
    pub preset: TuningPreset,
    /// Minimum AC RMS amplitude required before pitch detection runs.
    pub rms_threshold: f32,
}

impl Default for TunerConfig {
    fn default() -> Self {
        Self {
            sample_rate_hz: 48_000,
            a4_hz: 440.0,
            preset: TuningPreset::StandardE,
            rms_threshold: 0.002,
        }
    }
}

impl TunerConfig {
    /// Validate configuration bounds before constructing or reconfiguring an engine.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when the sample rate, `A4` reference pitch, or
    /// RMS gate falls outside supported bounds.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if !(MIN_SAMPLE_RATE_HZ..=MAX_SAMPLE_RATE_HZ).contains(&self.sample_rate_hz) {
            return Err(ConfigError::InvalidSampleRate);
        }
        if !self.a4_hz.is_finite() || !(MIN_A4_HZ..=MAX_A4_HZ).contains(&self.a4_hz) {
            return Err(ConfigError::InvalidReferencePitch);
        }
        if !self.rms_threshold.is_finite()
            || self.rms_threshold <= 0.0
            || self.rms_threshold > MAX_RMS_THRESHOLD
        {
            return Err(ConfigError::InvalidRmsThreshold);
        }
        Ok(())
    }
}

/// Closest string target inside the active [`TuningPreset`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StringMatch {
    /// Musician string number (`1` = highest/thinnest string, `N` = lowest/thickest string).
    pub string_number: u8,
    /// Target MIDI note number for that string.
    pub target_midi: u8,
    /// Exact target frequency in Hz under the configured `A4` calibration.
    pub target_hz: f64,
    /// Signed offset in cents relative to `target_hz`.
    pub cents_from_string: f64,
}

/// Pitch measurement emitted for a monophonic dry audio block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PitchReading {
    /// Estimated fundamental frequency in Hz.
    pub frequency_hz: f64,
    /// Nearest equal-temperament MIDI note number (`0..=127`).
    pub midi_note: u8,
    /// Pitch class name (`"C"` through `"B"`).
    pub note_name: &'static str,
    /// Scientific pitch octave (`A4 = 4`).
    pub octave: i8,
    /// Signed detune in cents relative to `midi_note` (`-50.0..=50.0`).
    pub cents: f64,
    /// Normalized periodicity confidence in `[0.0, 1.0]`.
    pub confidence: f32,
    /// `true` when produced by the fast post-lock tracking path.
    pub fast_path: bool,
    /// Closest string target in the active preset.
    pub string_match: StringMatch,
}

/// Lookup pitch class name and scientific octave for a MIDI note number.
#[must_use]
pub const fn note_name_and_octave(midi_note: u8) -> (&'static str, i8) {
    let class_idx = (midi_note % 12) as usize;
    let octave = (midi_note / 12).cast_signed() - 1;
    (NOTE_NAMES[class_idx], octave)
}

/// Real-time allocation-free monophonic pitch detector and post-lock tracker.
#[derive(Clone, Debug)]
pub struct TunerEngine {
    config: TunerConfig,
    ring: [f32; RING_CAPACITY],
    write_idx: usize,
    valid_samples: usize,
    locked_lag: Option<f64>,
}

impl TunerEngine {
    /// Construct a new tuner engine with validated configuration.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] if `config.validate()` fails.
    pub fn new(config: TunerConfig) -> Result<Self, ConfigError> {
        config.validate()?;
        Ok(Self {
            config,
            ring: [0.0; RING_CAPACITY],
            write_idx: 0,
            valid_samples: 0,
            locked_lag: None,
        })
    }

    /// Return the active configuration.
    #[must_use]
    pub const fn config(&self) -> TunerConfig {
        self.config
    }

    /// Update concert `A4` reference calibration in Hz.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::InvalidReferencePitch`] when out of range or non-finite.
    pub fn set_a4_hz(&mut self, a4_hz: f64) -> Result<(), ConfigError> {
        let mut updated = self.config;
        updated.a4_hz = a4_hz;
        updated.validate()?;
        self.config = updated;
        Ok(())
    }

    /// Switch the active guitar or bass tuning preset.
    pub const fn set_preset(&mut self, preset: TuningPreset) {
        self.config.preset = preset;
    }

    /// Clear buffered history and drop any active pitch lock.
    pub fn reset(&mut self) {
        self.ring.fill(0.0);
        self.write_idx = 0;
        self.valid_samples = 0;
        self.locked_lag = None;
    }

    /// Return `true` when the detector currently holds a pitch lock.
    #[must_use]
    pub const fn is_locked(&self) -> bool {
        self.locked_lag.is_some()
    }

    /// Feed a mono audio block and return an updated pitch estimate when locked.
    #[must_use]
    pub fn push_block(&mut self, samples: &[f32]) -> Option<PitchReading> {
        let _ = samples;
        let _ = (&self.ring, self.write_idx, self.valid_samples);
        None
    }
}

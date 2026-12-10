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
const MAX_DETECTABLE_HZ: f64 = 2200.0;
const YIN_PRIMARY_THRESHOLD: f64 = 0.15;
const YIN_SECONDARY_THRESHOLD: f64 = 0.22;
const GOLDEN_ITERS: usize = 24;
const INV_PHI: f64 = 0.618_033_988_749_894_9; // (sqrt(5) - 1) / 2
const FAST_HOLD_BLOCKS: u8 = 8;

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
#[cfg_attr(kani, derive(kani::Arbitrary))]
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

#[inline]
const fn ring_slot(write_idx: usize, age: usize) -> Option<usize> {
    if write_idx >= RING_CAPACITY || age >= RING_CAPACITY {
        return None;
    }
    Some((write_idx + RING_CAPACITY - 1 - age) % RING_CAPACITY)
}

#[inline]
const fn advance_cursor(write_idx: usize, valid_samples: usize, push_len: usize) -> (usize, usize) {
    if write_idx >= RING_CAPACITY {
        return (0, 0);
    }
    let next_write = (write_idx + (push_len % RING_CAPACITY)) % RING_CAPACITY;
    let next_valid = match valid_samples.checked_add(push_len) {
        Some(total) if total <= RING_CAPACITY => total,
        _ => RING_CAPACITY,
    };
    (next_write, next_valid)
}

#[inline]
const fn tier_has_coverage(valid_samples: usize, window: usize, max_lag: usize) -> Option<usize> {
    let Some(needed) = window.checked_add(max_lag) else {
        return None;
    };
    if needed > RING_CAPACITY || valid_samples < needed {
        return None;
    }
    Some(needed)
}

#[inline]
#[allow(clippy::cast_precision_loss)]
fn golden_bracket(k0: usize, tau_min: usize, max_lag: usize) -> Option<(f64, f64)> {
    if tau_min >= max_lag || k0 < tau_min || k0 > max_lag {
        return None;
    }
    let lo = k0.saturating_sub(1).max(tau_min);
    let hi = k0.saturating_add(1).min(max_lag);
    if hi <= lo {
        return None;
    }
    Some((lo as f64, hi as f64))
}

#[inline]
fn string_number_from_index(len: usize, index: usize) -> Option<u8> {
    if index >= len || len > 16 {
        return None;
    }
    let rev = len - index;
    u8::try_from(rev).ok()
}

/// Real-time allocation-free monophonic pitch detector and post-lock tracker.
#[derive(Clone, Debug)]
pub struct TunerEngine {
    config: TunerConfig,
    ring: [f32; RING_CAPACITY],
    write_idx: usize,
    valid_samples: usize,
    locked_lag: Option<f64>,
    fast_hold_blocks: u8,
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
            fast_hold_blocks: 0,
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
        self.fast_hold_blocks = 0;
    }

    /// Return `true` when the detector currently holds a pitch lock.
    #[must_use]
    pub const fn is_locked(&self) -> bool {
        self.locked_lag.is_some()
    }

    /// Feed a mono audio block and return an updated pitch estimate when locked.
    #[must_use]
    pub fn push_block(&mut self, samples: &[f32]) -> Option<PitchReading> {
        if samples.is_empty() || !samples.iter().all(|sample| sample.is_finite()) {
            if !samples.is_empty() {
                self.reset();
            }
            return None;
        }

        self.write_samples(samples);

        if self.fast_hold_blocks > 0
            && let Some(est) = self.estimate_tier(FAST_WINDOW, FAST_MAX_LAG, true)
        {
            self.locked_lag = Some(est.lag);
            self.fast_hold_blocks = FAST_HOLD_BLOCKS;
            return Some(self.build_reading(est.lag, est.confidence, true));
        }

        if self.fast_hold_blocks > 0 {
            self.fast_hold_blocks -= 1;
        }

        if let Some(est) = self.estimate_tier(FULL_WINDOW, FULL_MAX_LAG, false) {
            self.locked_lag = Some(est.lag);
            #[allow(clippy::cast_precision_loss)]
            let within_fast_range = est.lag <= FAST_MAX_LAG as f64;
            self.fast_hold_blocks = if within_fast_range {
                FAST_HOLD_BLOCKS
            } else {
                0
            };
            return Some(self.build_reading(est.lag, est.confidence, false));
        }

        self.locked_lag = None;
        None
    }

    fn write_samples(&mut self, samples: &[f32]) {
        if samples.len() >= RING_CAPACITY {
            let tail = &samples[samples.len() - RING_CAPACITY..];
            self.ring.copy_from_slice(tail);
            self.write_idx = 0;
            self.valid_samples = RING_CAPACITY;
            return;
        }

        let mut cursor = self.write_idx;
        for &sample in samples {
            self.ring[cursor] = sample;
            cursor = (cursor + 1) % RING_CAPACITY;
        }
        let (next_write, next_valid) =
            advance_cursor(self.write_idx, self.valid_samples, samples.len());
        self.write_idx = next_write;
        self.valid_samples = next_valid;
    }

    fn copy_recent_linear(&self, dst: &mut [f32; RING_CAPACITY], count: usize) -> Option<usize> {
        let len = count.min(self.valid_samples).min(RING_CAPACITY);
        for (age, slot) in dst.iter_mut().take(len).enumerate() {
            let ring_idx = ring_slot(self.write_idx, age)?;
            *slot = self.ring[ring_idx];
        }
        Some(len)
    }

    #[allow(clippy::cast_precision_loss)]
    fn estimate_tier(&self, window: usize, max_lag: usize, fast: bool) -> Option<LagEstimate> {
        let needed = tier_has_coverage(self.valid_samples, window, max_lag)?;
        let mut linear = [0.0_f32; RING_CAPACITY];
        let copied = self.copy_recent_linear(&mut linear, needed)?;
        if copied < needed {
            return None;
        }
        let slice = &linear[..needed];

        if !has_ac_energy(slice, self.config.rms_threshold) {
            return None;
        }

        let sr = f64::from(self.config.sample_rate_hz);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let tau_min = ((sr / MAX_DETECTABLE_HZ).floor() as usize).clamp(4, max_lag - 3);
        let search_max = max_lag - 2;
        if tau_min >= search_max {
            return None;
        }

        let mut diff = [0.0_f64; FULL_MAX_LAG + 1];
        let mut cmndf = [1.0_f64; FULL_MAX_LAG + 1];
        let mut running_sum = 0.0_f64;

        for tau in 1..=max_lag {
            let d = squared_diff(slice, window, tau);
            diff[tau] = d;
            running_sum += d;
            if running_sum > 0.0 {
                cmndf[tau] = d * (tau as f64) / running_sum;
            }
        }

        let k0 = pick_yin_lag(&cmndf[..=search_max], tau_min, search_max, fast)?;
        let discrete_lag = descend_raw_diff(&diff[..=search_max], k0, tau_min, search_max);
        let cmndf_val = cmndf[discrete_lag];
        #[allow(clippy::cast_possible_truncation)]
        let confidence = (1.0 - cmndf_val).clamp(0.0, 1.0) as f32;

        let continuous_lag =
            refine_continuous_lag(slice, window, discrete_lag, tau_min, search_max);

        Some(LagEstimate {
            lag: continuous_lag,
            confidence,
        })
    }

    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    fn build_reading(&self, lag: f64, confidence: f32, fast_path: bool) -> PitchReading {
        let freq_hz = f64::from(self.config.sample_rate_hz) / lag;
        let a4_hz = self.config.a4_hz;
        let midi_exact = 69.0 + 12.0 * (freq_hz / a4_hz).log2();
        let midi_rounded = midi_exact.round().clamp(0.0, 127.0);
        let midi_note = midi_rounded as u8;
        let (note_name, octave) = note_name_and_octave(midi_note);
        let note_hz = a4_hz * ((f64::from(midi_note) - 69.0) / 12.0).exp2();
        let cents = 1200.0 * (freq_hz / note_hz).log2();

        let string_match = match_preset_string(self.config.preset, freq_hz, a4_hz, midi_exact);

        PitchReading {
            frequency_hz: freq_hz,
            midi_note,
            note_name,
            octave,
            cents,
            confidence,
            fast_path,
            string_match,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct LagEstimate {
    lag: f64,
    confidence: f32,
}

#[allow(clippy::cast_precision_loss)]
fn has_ac_energy(samples: &[f32], rms_threshold: f32) -> bool {
    if samples.is_empty() {
        return false;
    }
    let mut sum = 0.0_f64;
    let mut sum_sq = 0.0_f64;
    for &sample in samples {
        let v = f64::from(sample);
        sum += v;
        sum_sq += v * v;
    }
    let n = samples.len() as f64;
    let mean = sum / n;
    let variance = (sum_sq / n - mean * mean).max(0.0);
    let ac_rms = variance.sqrt();
    ac_rms >= f64::from(rms_threshold)
}

#[inline]
fn squared_diff(samples: &[f32], window: usize, tau: usize) -> f64 {
    let mut acc = 0.0_f64;
    let reference = &samples[..window];
    let delayed = &samples[tau..tau + window];
    for (&a, &b) in reference.iter().zip(delayed.iter()) {
        let delta = f64::from(a) - f64::from(b);
        acc += delta * delta;
    }
    acc
}

fn pick_yin_lag(cmndf: &[f64], tau_min: usize, search_max: usize, fast: bool) -> Option<usize> {
    let mut tau = tau_min;
    while tau <= search_max {
        if cmndf[tau] < YIN_PRIMARY_THRESHOLD {
            while tau < search_max && cmndf[tau + 1] < cmndf[tau] {
                tau += 1;
            }
            return Some(tau);
        }
        tau += 1;
    }

    if fast {
        return None;
    }

    let mut best_tau = None;
    let mut best_val = YIN_SECONDARY_THRESHOLD;
    for (idx, &val) in cmndf.iter().enumerate().take(search_max + 1).skip(tau_min) {
        if val < best_val {
            best_val = val;
            best_tau = Some(idx);
        }
    }
    best_tau
}

fn descend_raw_diff(diff: &[f64], start_tau: usize, tau_min: usize, search_max: usize) -> usize {
    let mut tau = start_tau.clamp(tau_min, search_max);
    while tau < search_max && diff[tau + 1] < diff[tau] {
        tau += 1;
    }
    while tau > tau_min && diff[tau - 1] < diff[tau] {
        tau -= 1;
    }
    tau
}

/// Evaluate continuous fractional-lag squared error via 4-point Catmull-Rom cubic interpolation.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn catmull_rom_lag_error(samples: &[f32], window: usize, tau: f64) -> f64 {
    let base = tau.floor();
    let base_idx = base as usize;
    let f = tau - base;
    let f2 = f * f;
    let f3 = f2 * f;

    // Uniform Catmull-Rom spline basis (tension = 0.5), continuous across integer boundaries.
    let weight_prev = (-f + 2.0 * f2 - f3) * 0.5;
    let weight_cur = 1.0 - 2.5 * f2 + 1.5 * f3;
    let weight_next = (f + 4.0 * f2 - 3.0 * f3) * 0.5;
    let weight_far = (f3 - f2) * 0.5;

    if base_idx < 1 || base_idx + 2 + window > samples.len() {
        return f64::MAX;
    }

    let mut acc = 0.0_f64;
    let reference = &samples[..window];
    let prev = &samples[base_idx - 1..base_idx - 1 + window];
    let cur = &samples[base_idx..base_idx + window];
    let next = &samples[base_idx + 1..base_idx + 1 + window];
    let far = &samples[base_idx + 2..base_idx + 2 + window];

    for j in 0..window {
        let interp = weight_prev * f64::from(prev[j])
            + weight_cur * f64::from(cur[j])
            + weight_next * f64::from(next[j])
            + weight_far * f64::from(far[j]);
        let delta = f64::from(reference[j]) - interp;
        acc += delta * delta;
    }
    acc
}

#[allow(clippy::cast_precision_loss)]
fn refine_continuous_lag(
    samples: &[f32],
    window: usize,
    k0: usize,
    tau_min: usize,
    search_max: usize,
) -> f64 {
    let Some((mut a, mut b)) = golden_bracket(k0, tau_min, search_max) else {
        return k0 as f64;
    };

    let mut x1 = b - INV_PHI * (b - a);
    let mut x2 = a + INV_PHI * (b - a);
    let mut f1 = catmull_rom_lag_error(samples, window, x1);
    let mut f2 = catmull_rom_lag_error(samples, window, x2);

    for _ in 0..GOLDEN_ITERS {
        if f1 < f2 {
            b = x2;
            x2 = x1;
            f2 = f1;
            x1 = b - INV_PHI * (b - a);
            f1 = catmull_rom_lag_error(samples, window, x1);
        } else {
            a = x1;
            x1 = x2;
            f1 = f2;
            x2 = a + INV_PHI * (b - a);
            f2 = catmull_rom_lag_error(samples, window, x2);
        }
    }

    f64::midpoint(a, b)
}

fn match_preset_string(
    preset: TuningPreset,
    freq_hz: f64,
    a4_hz: f64,
    midi_exact: f64,
) -> StringMatch {
    let strings = preset.strings_midi();
    let mut best_idx = 0_usize;
    let mut best_dist = f64::MAX;
    for (idx, &midi) in strings.iter().enumerate() {
        let dist = (midi_exact - f64::from(midi)).abs();
        if dist < best_dist {
            best_dist = dist;
            best_idx = idx;
        }
    }
    let target_midi = strings[best_idx];
    let target_hz = a4_hz * ((f64::from(target_midi) - 69.0) / 12.0).exp2();
    let cents_from_string = 1200.0 * (freq_hz / target_hz).log2();
    let string_number = string_number_from_index(strings.len(), best_idx).unwrap_or(1);

    StringMatch {
        string_number,
        target_midi,
        target_hz,
        cents_from_string,
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(2)]
    fn ring_indexing_and_capacity_are_bounded() {
        let write_idx: usize = kani::any();
        let valid_samples: usize = kani::any();
        let push_len: usize = kani::any();
        let age: usize = kani::any();
        kani::assume(write_idx < RING_CAPACITY);
        kani::assume(valid_samples <= RING_CAPACITY);

        let (next_write, next_valid) = advance_cursor(write_idx, valid_samples, push_len);
        assert!(next_write < RING_CAPACITY);
        assert!(next_valid <= RING_CAPACITY);
        assert!(next_valid >= valid_samples);

        if age < next_valid {
            let slot = ring_slot(next_write, age).expect("valid cursor and age produce slot");
            assert!(slot < RING_CAPACITY);
        }

        kani::cover!(push_len > RING_CAPACITY && next_valid == RING_CAPACITY);
        kani::cover!(valid_samples == 0 && push_len == 128 && next_valid == 128);
    }

    #[kani::proof]
    #[kani::unwind(2)]
    fn yin_windows_and_golden_bracket_stay_in_bounds() {
        let fast: bool = kani::any();
        let valid_samples: usize = kani::any();
        let tau: usize = kani::any();
        let k0: usize = kani::any();

        let (window, max_lag) = if fast {
            (FAST_WINDOW, FAST_MAX_LAG)
        } else {
            (FULL_WINDOW, FULL_MAX_LAG)
        };

        if let Some(needed) = tier_has_coverage(valid_samples, window, max_lag) {
            assert!(needed <= valid_samples);
            assert!(needed <= RING_CAPACITY);

            let j: usize = kani::any();
            kani::assume(j < window && tau >= 1 && tau <= max_lag);
            assert!(j + tau < needed);

            let tau_min = 21_usize;
            let search_max = max_lag - 2;
            if let Some((a, b)) = golden_bracket(k0, tau_min, search_max) {
                assert!(a >= tau_min as f64);
                assert!(b <= search_max as f64);
                assert!(a < b);
                let base_idx = a as usize;
                let base_hi = b as usize;
                assert!(base_idx >= 1);
                assert!(base_hi + 2 + window <= needed);
            }
        }

        kani::cover!(fast && valid_samples == FAST_RECENT_SAMPLES);
        kani::cover!(!fast && valid_samples == RING_CAPACITY);
    }

    #[kani::proof]
    #[kani::unwind(8)]
    fn preset_string_matching_is_valid_across_all_presets() {
        let preset: TuningPreset = kani::any();
        let strings = preset.strings_midi();
        assert!(!strings.is_empty());
        assert!(strings.len() <= 6);

        let index: usize = kani::any();
        kani::assume(index < strings.len());
        let number = string_number_from_index(strings.len(), index).expect("valid string index");
        assert!(usize::from(number) >= 1 && usize::from(number) <= strings.len());

        for pair in strings.windows(2) {
            assert!(pair[0] < pair[1]);
        }

        let midi: u8 = kani::any();
        kani::assume(midi <= 127);
        let (name, octave) = note_name_and_octave(midi);
        assert!(!name.is_empty());
        assert!((-1..=9).contains(&octave));

        kani::cover!(preset == TuningPreset::BassStandardE && strings.len() == 4);
        kani::cover!(preset == TuningPreset::DropA && strings[0] == 33);
    }
}

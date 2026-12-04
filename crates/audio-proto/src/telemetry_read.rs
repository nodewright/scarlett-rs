//! Read known v1 fields from an immutable, privately copied telemetry page.
use crate::output_header;
use crate::telemetry_page::RxIntervals;

/// Counters for one stream direction in a single publication.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StreamCounts {
    /// Completed USB URBs (RX for capture, TX for playback).
    pub completed_urbs: Option<u64>,
    /// Xruns since the start of this reset epoch.
    pub epoch_xruns: Option<u64>,
    /// Xruns since attachment, including previous reset epochs.
    pub lifetime_xruns: Option<u64>,
}

/// Clock observations from one publication, in the v1 wire units.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClockReadings {
    /// Thousandths of a ppm against `CLOCK_MONOTONIC_RAW`, positive if faster.
    pub drift_millippm: Option<i32>,
    /// Nominal frames per microframe, unsigned Q16.16.
    pub nominal_q16_16: Option<u32>,
    /// Measured frames per microframe, unsigned Q16.16.
    pub measured_q16_16: Option<u32>,
}

/// A v1 view whose header and publication identity have been checked.
pub struct StableTelemetry<'a> {
    words: &'a [[u8; 4]; 68],
}

impl<'a> StableTelemetry<'a> {
    /// Validate a private copy bracketed by the caller's two generation loads.
    /// Both loads and the copy must be ordered against one publisher on the
    /// same attachment, with no reuse of a generation while the read is in
    /// flight. A shared, concurrently written mapping is not a private copy.
    /// Return `None` for an incomplete, incompatible or unstable publication.
    #[must_use]
    pub fn from_copy(before: u64, bytes: &'a [u8], after: u64) -> Option<Self> {
        if bytes.len() < 4096 || before != after || before & 1 != 0 {
            return None;
        }
        let (words, _) = bytes.as_chunks::<4>();
        let view = Self {
            words: words.first_chunk()?,
        };
        if !output_header::accepts(view.word(0), view.word(4), view.word(8), 272, 4096)
            || view.generation() != before
        {
            return None;
        }
        Some(view)
    }

    fn word(&self, offset: usize) -> u32 {
        u32::from_le_bytes(self.words[offset / 4])
    }

    fn wide(&self, offset: usize) -> u64 {
        u64::from(self.word(offset)) | (u64::from(self.word(offset + 4)) << 32)
    }

    fn valid(&self, bit: u32) -> bool {
        self.word(36) & (1 << bit) != 0
    }

    fn count(&self, offset: usize, bit: u32) -> Option<u64> {
        self.valid(bit).then(|| self.wide(offset))
    }

    /// Stable attachment-local generation.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.wide(16)
    }

    /// Identity of the published reset epoch.
    #[must_use]
    pub fn reset_epoch(&self) -> u64 {
        self.wide(24)
    }

    /// Raw state at byte 32. An unknown code is not a known lifecycle phase.
    #[must_use]
    pub fn driver_state_code(&self) -> u32 {
        self.word(32)
    }

    /// RX completions and capture xruns, each qualified independently.
    #[must_use]
    pub fn capture_counts(&self) -> StreamCounts {
        StreamCounts {
            completed_urbs: self.count(40, 0),
            epoch_xruns: self.count(56, 2),
            lifetime_xruns: self.count(256, 11),
        }
    }

    /// TX completions and playback xruns, each qualified independently.
    #[must_use]
    pub fn playback_counts(&self) -> StreamCounts {
        StreamCounts {
            completed_urbs: self.count(48, 1),
            epoch_xruns: self.count(64, 3),
            lifetime_xruns: self.count(264, 12),
        }
    }

    /// Return drift, nominal feedback and measured feedback independently.
    #[must_use]
    pub fn clock_readings(&self) -> ClockReadings {
        ClockReadings {
            drift_millippm: self.valid(6).then(|| self.word(232).cast_signed()),
            nominal_q16_16: self.valid(7).then(|| self.word(236)),
            measured_q16_16: self.valid(8).then(|| self.word(240)),
        }
    }

    /// Sixteen jitter counts, or `None` when the entire group is unavailable.
    #[must_use]
    pub fn rx_jitter_counts(&self) -> Option<[u64; 16]> {
        if !self.valid(5) {
            return None;
        }
        Some(core::array::from_fn(|i| self.wide(104 + 8 * i)))
    }

    /// Last, minimum, maximum and mean RX completion intervals, in ns.
    /// The publisher marks the four observations available together.
    #[must_use]
    pub fn rx_intervals(&self) -> Option<RxIntervals> {
        self.valid(4).then(|| RxIntervals {
            last: self.wide(72),
            min: self.wide(80),
            max: self.wide(88),
            mean: self.wide(96),
        })
    }

    /// Input 1 and input 2 peak magnitudes in Q31 for the publication window.
    /// Each input returns `None` for a clear validity bit or a negative wire value.
    #[must_use]
    pub fn input_peaks_q31(&self) -> [Option<u32>; 2] {
        let peak = |offset, bit| {
            let value = self.word(offset);
            (self.valid(bit) && value.cast_signed() >= 0).then_some(value)
        };
        [peak(244, 9), peak(248, 10)]
    }
}

#[cfg(kani)]
mod proofs {
    use super::StableTelemetry;

    #[kani::proof]
    fn counters_and_clock_use_their_own_offsets_widths_and_validity() {
        let b: [u8; 4096] = kani::any();
        let wide = |at: usize| u64::from_le_bytes(b[at..at + 8].try_into().unwrap());
        let word = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
        let generation = wide(16);
        if let Some(view) = StableTelemetry::from_copy(generation, &b, generation) {
            let capture = view.capture_counts();
            let playback = view.playback_counts();
            let clock = view.clock_readings();
            let valid = word(36);
            assert_eq!(capture.completed_urbs, (valid & 1 != 0).then(|| wide(40)));
            assert_eq!(playback.completed_urbs, (valid & 2 != 0).then(|| wide(48)));
            assert_eq!(capture.epoch_xruns, (valid & 4 != 0).then(|| wide(56)));
            assert_eq!(playback.epoch_xruns, (valid & 8 != 0).then(|| wide(64)));
            assert_eq!(
                capture.lifetime_xruns,
                (valid & 0x800 != 0).then(|| wide(256))
            );
            assert_eq!(
                playback.lifetime_xruns,
                (valid & 0x1000 != 0).then(|| wide(264))
            );
            let drift = i32::from_le_bytes(b[232..236].try_into().unwrap());
            assert_eq!(clock.drift_millippm, (valid & 64 != 0).then_some(drift));
            assert_eq!(clock.nominal_q16_16, (valid & 128 != 0).then(|| word(236)));
            assert_eq!(clock.measured_q16_16, (valid & 256 != 0).then(|| word(240)));
            kani::cover!(valid == 0 && wide(264) == u64::MAX);
            kani::cover!(valid == u32::MAX && drift == i32::MIN);
            kani::cover!(
                valid == 0x880
                    && capture.lifetime_xruns == Some(u64::MAX)
                    && clock.nominal_q16_16 == Some(0)
                    && clock.measured_q16_16.is_none()
            );
            kani::cover!(valid == 0x100 && clock.measured_q16_16 == Some(0));
        }
    }

    #[kani::proof]
    fn reader_requires_a_complete_compatible_copy_and_three_equal_even_generations() {
        let bytes: [u8; 4097] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        let before: u64 = kani::any();
        let after: u64 = kani::any();
        let view = StableTelemetry::from_copy(before, &bytes[..len], after);
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let wide = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        let fits = len >= 4096
            && bytes[..4] == *b"SRCS"
            && bytes[6..8] == [1, 0]
            && (272..=4096).contains(&word(8));
        let stable = before % 2 == 0 && before == wide(16) && after == wide(16);
        assert_eq!(view.is_some(), fits && stable);
        if let Some(view) = view {
            assert_eq!(view.generation(), before);
            assert_eq!(view.reset_epoch(), wide(24));
            assert_eq!(view.driver_state_code(), word(32));
            let counts = view.rx_jitter_counts();
            assert_eq!(counts.is_some(), bytes[36] & 32 != 0);
            if let Some(counts) = counts {
                let i: usize = kani::any();
                kani::assume(i < 16);
                assert_eq!(counts[i], wide(104 + 8 * i));
                kani::cover!(i == 15 && counts[i] == 0 && before == u64::MAX - 1);
            }
            kani::cover!(
                len == 4097
                    && word(8) == 4096
                    && bytes[4] != 0
                    && word(32) > 10
                    && counts.is_none()
            );
        }
        kani::cover!(fits && before == after && before == wide(16) && before % 2 == 1);
        kani::cover!(fits && before == after && before % 2 == 0 && before != wide(16));
        kani::cover!(fits && before == wide(16) && before % 2 == 0 && after != before);
    }

    #[kani::proof]
    fn interval_group_and_input_peaks_match_the_v1_bytes() {
        let b: [u8; 4096] = kani::any();
        let wide = |at: usize| u64::from_le_bytes(b[at..at + 8].try_into().unwrap());
        let generation = wide(16);
        if let Some(view) = StableTelemetry::from_copy(generation, &b, generation) {
            let intervals = view.rx_intervals();
            assert_eq!(intervals.is_some(), b[36] & 16 != 0);
            if let Some(ns) = intervals {
                assert_eq!(ns.last, wide(72));
                assert_eq!(ns.min, wide(80));
                assert_eq!(ns.max, wide(88));
                assert_eq!(ns.mean, wide(96));
            }
            let first = i32::from_le_bytes(b[244..248].try_into().unwrap());
            let second = i32::from_le_bytes(b[248..252].try_into().unwrap());
            let [left, right] = view.input_peaks_q31();
            assert_eq!(
                left,
                if b[37] & 2 == 0 {
                    None
                } else {
                    u32::try_from(first).ok()
                }
            );
            assert_eq!(
                right,
                if b[37] & 4 == 0 {
                    None
                } else {
                    u32::try_from(second).ok()
                }
            );
            kani::cover!(intervals.is_some() && wide(96) == u64::MAX && b[36] & 32 == 0);
            kani::cover!(
                intervals.is_none() && wide(72) != 0 && right == Some(0) && left.is_none()
            );
            kani::cover!(b[37] & 6 == 6 && first == i32::MIN && right == Some(i32::MAX as u32));
            kani::cover!(left == Some(0) && right.is_none() && second == -1);
        }
    }
}

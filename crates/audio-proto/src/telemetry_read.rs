//! Read known v1 fields from an immutable, privately copied telemetry page.
use crate::output_header;

/// Counters for one stream direction in a single publication.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StreamCounts {
    /// Completed USB URBs since reset (RX for capture, TX for playback).
    pub completed_urbs: Option<u64>,
    /// Xruns since the start of this reset epoch.
    pub epoch_xruns: Option<u64>,
    /// Xruns since attachment, including previous reset epochs.
    pub lifetime_xruns: Option<u64>,
}

/// Clock observations from one publication, in the v1 wire units.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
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
        StreamCounts::default()
    }

    /// TX completions and playback xruns, each qualified independently.
    #[must_use]
    pub fn playback_counts(&self) -> StreamCounts {
        StreamCounts::default()
    }

    /// Return drift, nominal feedback and measured feedback independently.
    #[must_use]
    pub fn clock_readings(&self) -> ClockReadings {
        ClockReadings::default()
    }

    /// Sixteen jitter counts, or `None` when the entire group is unavailable.
    #[must_use]
    pub fn rx_jitter_counts(&self) -> Option<[u64; 16]> {
        if self.word(36) & (1 << 5) == 0 {
            return None;
        }
        Some(core::array::from_fn(|i| self.wide(104 + 8 * i)))
    }
}

#[cfg(kani)]
mod proofs {
    use super::StableTelemetry;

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
}

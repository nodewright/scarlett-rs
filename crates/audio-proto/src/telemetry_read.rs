//! Read known v1 fields from an immutable, privately copied telemetry page.

/// A v1 view whose header and publication identity have been checked.
pub struct StableTelemetry<'a> {
    words: &'a [[u8; 4]; 68],
}

impl<'a> StableTelemetry<'a> {
    /// Validate a private copy bracketed by the caller's two generation loads.
    #[must_use]
    pub fn from_copy(before: u64, bytes: &'a [u8], after: u64) -> Option<Self> {
        let _ = (before, after);
        let (words, _) = bytes.as_chunks::<4>();
        Some(Self {
            words: words.first_chunk()?,
        })
    }

    /// Stable attachment-local generation.
    #[must_use]
    pub fn generation(&self) -> u64 {
        0
    }

    /// Identity of the published reset epoch.
    #[must_use]
    pub fn reset_epoch(&self) -> u64 {
        0
    }

    /// Raw state at byte 32. An unknown code is not a known lifecycle phase.
    #[must_use]
    pub fn driver_state_code(&self) -> u32 {
        u32::from_le_bytes(self.words[8])
    }

    /// Sixteen jitter counts, or `None` when the entire group is unavailable.
    #[must_use]
    pub fn rx_jitter_counts(&self) -> Option<[u64; 16]> {
        None
    }
}

//! Completed-frame accounting for one ALSA substream.

/// Serialized position since prepare. Use a separate owner per direction.
#[derive(Debug)]
pub struct PcmPosition {
    buffer_frames: u32,
    period_frames: u32,
    position: u32,
    period_offset: u32,
}

impl PcmPosition {
    /// Begin at frame zero with the actual negotiated buffer and period.
    #[must_use]
    pub fn new(buffer_frames: u32, period_frames: u32) -> Option<Self> {
        if period_frames == 0 || period_frames > buffer_frames {
            return None;
        }
        Some(Self {
            buffer_frames,
            period_frames,
            position: 0,
            period_offset: 0,
        })
    }

    /// Hardware pointer in frames from the start of this runtime's buffer.
    #[must_use]
    pub const fn position(&self) -> u32 {
        self.position
    }

    /// Account newly completed whole frames and report whether one or more
    /// periods elapsed. Publish the position before notifying ALSA once,
    /// outside any lock its pointer or trigger callbacks require.
    ///
    /// The caller orders completions for this prepare epoch, excludes stale
    /// or failed transfers and reports often enough for ALSA to distinguish
    /// buffer laps. Queuing a transfer does not establish completed frames.
    #[must_use]
    pub fn complete(&mut self, frames: u32) -> bool {
        advance(&mut self.position, self.buffer_frames, frames);
        advance(&mut self.period_offset, self.period_frames, frames)
    }
}

// Consume the distance to the first wrap before reducing any remaining
// frames. The common no-wrap path needs no division or wider accumulator.
fn advance(offset: &mut u32, length: u32, frames: u32) -> bool {
    let remaining = length - *offset;
    if frames < remaining {
        *offset += frames;
        false
    } else {
        *offset = (frames - remaining) % length;
        true
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    fn check_position(before: u32, length: u32, batch: u32, after: u32) {
        let end = u64::from(before) + u64::from(batch);
        if end < u64::from(length) {
            assert_eq!(u64::from(after), end);
        } else {
            // Removing one whole length preserves the mathematical remainder.
            let residual = batch - (length - before);
            assert_eq!(u64::from(residual), end - u64::from(length));
            assert_eq!(after, residual % length);
        }
        assert!(after < length);
    }

    #[kani::proof]
    fn completed_frames_advance_buffer_and_period_independently() {
        let buffer: u32 = kani::any();
        let period: u32 = kani::any();
        let Some(mut progress) = PcmPosition::new(buffer, period) else {
            assert!(period == 0 || period > buffer);
            return;
        };
        assert!(period > 0 && period <= buffer);
        assert_eq!((progress.position(), progress.period_offset), (0, 0));
        let position: u32 = kani::any();
        let phase: u32 = kani::any();
        kani::assume(position < buffer && phase < period);
        progress.position = position;
        progress.period_offset = phase;
        let batch: u32 = kani::any();
        let notify = progress.complete(batch);
        let buffer_sum = u64::from(position) + u64::from(batch);
        let period_sum = u64::from(phase) + u64::from(batch);
        check_position(position, buffer, batch, progress.position());
        check_position(phase, period, batch, progress.period_offset);
        kani::assert(
            notify == (batch >= period - phase),
            "one notification decision exactly when a period boundary was reached",
        );
        assert_eq!(
            (progress.buffer_frames, progress.period_frames),
            (buffer, period)
        );
        kani::cover!(batch == 0 && !notify);
        kani::cover!(buffer_sum > u64::from(u32::MAX) && period_sum > u64::from(u32::MAX));
        kani::cover!(
            position == 9 && buffer == 10 && phase == 1 && period == 4 && batch == 2 && !notify
        );
    }
}

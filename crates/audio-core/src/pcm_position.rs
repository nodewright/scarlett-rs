//! Completed-frame accounting for one ALSA substream.

use core::num::NonZeroU32;
#[cfg(creusot)]
use creusot_std::prelude::*;

/// Serialized position since prepare. Use a separate owner per direction.
#[derive(Debug)]
pub struct PcmPosition {
    buffer_frames: NonZeroU32,
    period_frames: NonZeroU32,
    position: u32,
    period_offset: u32,
}

impl PcmPosition {
    /// Begin at frame zero with the actual negotiated buffer and period.
    #[must_use]
    #[cfg_attr(creusot, ensures(match result {
        None => period_frames@ == 0 || period_frames@ > buffer_frames@,
        Some(p) => 0 < period_frames@ && period_frames@ <= buffer_frames@ &&
            p.buffer_frames@ == buffer_frames@ && p.period_frames@ == period_frames@ &&
            p.position@ == 0 && p.period_offset@ == 0,
    }))]
    pub fn new(buffer_frames: u32, period_frames: u32) -> Option<Self> {
        let buffer_frames = NonZeroU32::new(buffer_frames)?;
        let period_frames = NonZeroU32::new(period_frames)?;
        if period_frames.get() > buffer_frames.get() {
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
    #[cfg_attr(creusot, ensures(result == self.position))]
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
    #[cfg_attr(creusot, requires(self.position@ < self.buffer_frames@ &&
        self.period_offset@ < self.period_frames@))]
    #[cfg_attr(creusot, ensures((^self).buffer_frames == self.buffer_frames &&
        (^self).period_frames == self.period_frames))]
    #[cfg_attr(creusot, ensures((^self).position@ == (self.position@ + frames@) % self.buffer_frames@ &&
        (^self).period_offset@ == (self.period_offset@ + frames@) % self.period_frames@))]
    #[cfg_attr(creusot, ensures(result == (self.period_offset@ + frames@ >= self.period_frames@)))]
    pub fn complete(&mut self, frames: u32) -> bool {
        advance(&mut self.position, self.buffer_frames, frames);
        advance(&mut self.period_offset, self.period_frames, frames)
    }
}

// The sum of two u32 frame counts fits in u64. Only divide at a boundary.
#[cfg_attr(creusot, requires((*offset)@ < length@))]
#[cfg_attr(creusot, ensures((^offset)@ == ((*offset)@ + frames@) % length@ &&
    (^offset)@ < length@ && result == ((*offset)@ + frames@ >= length@)))]
fn advance(offset: &mut u32, length: NonZeroU32, frames: u32) -> bool {
    let end = u64::from(*offset) + u64::from(frames);
    let length = u64::from(length.get());
    let crossed = end >= length;
    let next = if crossed { end % length } else { end };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "next is below the u32 length"
    )]
    {
        *offset = next as u32;
    }
    crossed
}

#[cfg(kani)]
mod proofs {
    use super::*;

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
        // Creusot checks both modular postconditions, including the narrowing
        // cast, for every transition. Check the machine-level notification
        // decision independently against the distance to the next period.
        kani::assert(
            notify == (batch >= period - phase),
            "one notification decision exactly when a period boundary was reached",
        );
        assert_eq!(
            (progress.buffer_frames.get(), progress.period_frames.get()),
            (buffer, period)
        );
        if batch == 0 {
            assert_eq!(
                (progress.position(), progress.period_offset),
                (position, phase)
            );
        }
        kani::cover!(batch == 0 && !notify);
        kani::cover!(buffer_sum > u64::from(u32::MAX) && period_sum > u64::from(u32::MAX));
        kani::cover!(
            position == 9 && buffer == 10 && phase == 1 && period == 4 && batch == 2 && !notify
        );
    }
}

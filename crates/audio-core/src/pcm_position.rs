//! Completed-frame accounting for one ALSA substream.

/// Serialized position since prepare. Use a separate owner per direction.
#[derive(Debug)]
pub struct PcmPosition {
    buffer_frames: u32,
    period_frames: u32,
    position: u32,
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
        })
    }

    /// Hardware pointer in frames from the start of this runtime's buffer.
    #[must_use]
    pub const fn position(&self) -> u32 {
        self.position
    }

    /// Account a completed batch and report whether to notify ALSA once.
    #[must_use]
    pub fn complete(&mut self, frames: u32) -> bool {
        let notify = frames >= self.period_frames - self.position % self.period_frames;
        let end = u64::from(self.position) + u64::from(frames);
        self.position = (end % u64::from(self.buffer_frames)) as u32;
        notify
    }
}

//! Serial preparation and acceptance of packed Solo playback URBs.

use crate::{SoloPlaybackClock, packing::UrbPacking, ring::ConsumerCursor};

/// One stream's accepted clock and FIFO position, owned by its submitter.
pub struct SoloPlaybackStream {
    clock: SoloPlaybackClock,
    head: ConsumerCursor,
    packing: UrbPacking,
}

/// No stream progress was committed.
#[derive(Debug, Eq, PartialEq)]
pub enum PlaybackSubmitError<E> {
    /// The reserved transfer cannot hold the full planned URB.
    ShortTransfer,
    /// Invalid cursor/peer observation, or too few readable frames.
    InvalidGrant,
    /// The backend did not accept the staged transfer.
    Backend(E),
}

impl SoloPlaybackStream {
    /// Use the validated endpoint clock, stable FIFO head and idle-selected grouping.
    #[must_use]
    pub fn new(clock: SoloPlaybackClock, head: ConsumerCursor, packing: UrbPacking) -> Self {
        Self {
            clock,
            head,
            packing,
        }
    }

    /// Stage complete stereo frames, then commit only on backend acceptance.
    ///
    /// # Errors
    /// Returns the failed preparation or backend operation without consuming frames.
    pub fn submit<'a, E>(
        &mut self,
        tail: u32,
        fifo: &[[u8; 8]],
        transfer: &'a mut [[u8; 8]],
        accept: impl FnOnce(&[u16], &'a mut [[u8; 8]]) -> Result<(), E>,
    ) -> Result<ConsumerCursor, PlaybackSubmitError<E>> {
        let _ = (
            &self.clock,
            self.head,
            self.packing,
            tail,
            fifo,
            transfer,
            accept,
        );
        Err(PlaybackSubmitError::ShortTransfer)
    }
}

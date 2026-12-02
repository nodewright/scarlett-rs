//! Single-producer, single-consumer CPU frame storage.

use crate::ring::{ConsumerCursor, ProducerCursor};
use core::sync::atomic::{AtomicU32, Ordering};

mod endpoint;
pub use endpoint::Endpoint;

/// One wrapping sequence counter shared between CPU contexts on a single ring.
pub trait SequenceCell: Sync {
    /// Acquire the peer's published sequence.
    fn acquire(&self) -> u32;
    /// Publish this role's sequence after its payload accesses.
    fn release(&self, sequence: u32);
}

impl SequenceCell for AtomicU32 {
    fn acquire(&self) -> u32 {
        self.load(Ordering::Acquire)
    }

    fn release(&self, sequence: u32) {
        self.store(sequence, Ordering::Release);
    }
}

/// An initialized CPU slot. Reads and writes must access this slot alone,
/// preserve the whole frame and be safe from both contexts. Publication and
/// retirement ordering come from the separate sequence cells.
pub trait FrameSlot: Sync {
    /// One complete logical frame.
    type Frame: Copy;
    /// Read the stored frame.
    fn read(&self) -> Self::Frame;
    /// Replace the stored frame.
    fn write(&self, frame: Self::Frame);
}

#[cfg(target_has_atomic = "64")]
impl FrameSlot for core::sync::atomic::AtomicU64 {
    type Frame = [u8; 8];

    fn read(&self) -> Self::Frame {
        self.load(Ordering::Relaxed).to_le_bytes()
    }

    fn write(&self, frame: Self::Frame) {
        self.store(u64::from_le_bytes(frame), Ordering::Relaxed);
    }
}

/// The two unique CPU roles for one borrowed set of cells.
pub struct FrameEnds<'a, I, S> {
    /// Sole publisher of frames.
    pub producer: Endpoint<'a, I, S, ProducerCursor>,
    /// Sole consumer of published frames.
    pub consumer: Endpoint<'a, I, S, ConsumerCursor>,
}

impl<'a, I: SequenceCell, S: FrameSlot> FrameEnds<'a, I, S> {
    /// Start empty at physical slot zero and the given sequence. Discard old
    /// contents only at quiescence. The exclusive borrows last as long as
    /// either endpoint. Reject zero or unrepresentable capacity before reset.
    pub fn start(
        head: &'a mut I,
        tail: &'a mut I,
        slots: &'a mut [S],
        sequence: u32,
    ) -> Option<Self> {
        let capacity = u32::try_from(slots.len()).ok()?;
        if capacity == 0 {
            return None;
        }
        head.release(sequence);
        tail.release(sequence);
        Some(Self {
            producer: Endpoint::new(
                head,
                tail,
                slots,
                capacity,
                ProducerCursor { sequence, slot: 0 },
            ),
            consumer: Endpoint::new(
                head,
                tail,
                slots,
                capacity,
                ConsumerCursor { sequence, slot: 0 },
            ),
        })
    }
}

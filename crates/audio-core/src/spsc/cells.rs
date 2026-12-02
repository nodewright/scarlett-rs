use super::atomic::{self, AtomicU32, Ordering};

/// One wrapping sequence counter shared between CPU contexts on a single ring.
/// Implementations must provide coherent atomic loads and stores of this cell
/// with at least the documented acquire/release ordering.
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
impl FrameSlot for atomic::AtomicU64 {
    type Frame = [u8; 8];

    fn read(&self) -> Self::Frame {
        self.load(Ordering::Relaxed).to_le_bytes()
    }

    fn write(&self, frame: Self::Frame) {
        self.store(u64::from_le_bytes(frame), Ordering::Relaxed);
    }
}

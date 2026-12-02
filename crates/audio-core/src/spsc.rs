//! Single-producer, single-consumer CPU frame storage. The host Solo adapter
//! stores one eight-byte frame per `AtomicU64`. The cells are CPU-owned, not
//! USB transfer buffers or userspace mappings.

use crate::ring::{ConsumerCursor, ProducerCursor};
use core::sync::atomic;

mod cells;
mod endpoint;
pub use cells::{FrameSlot, SequenceCell};
pub use endpoint::Endpoint;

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
    /// Custom adapters must represent distinct storage for every supplied
    /// cell, with no outside writer or other alias accessing the payload.
    ///
    /// ```compile_fail,E0499
    /// use audio_core::spsc::FrameEnds;
    /// use core::sync::atomic::{AtomicU32, AtomicU64};
    /// let (mut h, mut t) = (AtomicU32::new(0), AtomicU32::new(0));
    /// let mut slots = [AtomicU64::new(0)];
    /// let mut old = FrameEnds::start(&mut h, &mut t, &mut slots, 0).unwrap();
    /// let _new = FrameEnds::start(&mut h, &mut t, &mut slots, 0);
    /// assert!(old.producer.try_write(&[[1; 8]]));
    /// ```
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

#[cfg(kani)]
mod proofs {
    use super::*;
    use atomic::{AtomicU32, AtomicU64};

    /// One fill, partial drain, refill and final drain. Compare the atomic cell
    /// copies to the production sequential copies, including untouched suffixes.
    #[kani::proof]
    #[kani::unwind(6)]
    fn cpu_transfers_match_sequential_fifo() {
        let sequence: u32 = kani::any();
        let before: [[u8; 8]; 3] = kani::any();
        let mut store = before;
        let mut slots = before.map(|frame| AtomicU64::new(u64::from_le_bytes(frame)));
        let (mut head, mut tail) = (AtomicU32::new(0), AtomicU32::new(1));
        let FrameEnds {
            mut producer,
            mut consumer,
        } = FrameEnds::start(&mut head, &mut tail, &mut slots, sequence).unwrap();
        let mut w = ProducerCursor { sequence, slot: 0 };
        let mut r = ConsumerCursor { sequence, slot: 0 };
        for _ in 0..2 {
            let input: [[u8; 8]; 4] = kani::any();
            let n: usize = kani::any();
            kani::assume(n <= input.len());
            let packet = &input[..n];
            let next = w.write_frames(r.sequence, &mut store, packet);
            assert_eq!(producer.try_write(packet), next.is_some());
            if let Some(cursor) = next {
                kani::cover!(cursor.sequence < w.sequence && cursor.slot < w.slot);
                w = cursor;
            }
            let mut out: [[u8; 8]; 4] = kani::any();
            let mut expected = out;
            let n: usize = kani::any();
            kani::assume(n <= out.len());
            let next = r.read_frames(w.sequence, &store, &mut expected[..n]);
            assert_eq!(consumer.try_read(&mut out[..n]), next.is_some());
            let frame: usize = kani::any();
            kani::assume(frame < out.len());
            kani::assert(
                u64::from_le_bytes(out[frame]) == u64::from_le_bytes(expected[frame]),
                "read the identical FIFO prefix or leave output unchanged",
            );
            if let Some(cursor) = next {
                r = cursor;
            }
        }
        assert_eq!(head.acquire(), r.sequence);
        assert_eq!(tail.acquire(), w.sequence);
        let frame: usize = kani::any();
        kani::assume(frame < slots.len());
        kani::assert(
            u64::from_le_bytes(slots[frame].read()) == u64::from_le_bytes(store[frame]),
            "initialized and untouched slots match sequential writes",
        );
    }
}

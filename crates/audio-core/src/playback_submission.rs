//! Serial preparation and acceptance of packed Solo playback URBs.

use crate::spsc::{Endpoint, FrameSlot, SequenceCell};
use crate::{SoloPlaybackClock, packing::UrbPacking, ring::ConsumerCursor};

/// One stream's accepted clock and FIFO position, owned by its submitter.
pub struct SoloPlaybackStream<R = ConsumerCursor> {
    clock: SoloPlaybackClock,
    head: R,
    packing: UrbPacking,
}

impl<'ring, I: SequenceCell, S: FrameSlot<Frame = [u8; 8]>>
    SoloPlaybackStream<Endpoint<'ring, I, S, ConsumerCursor>>
{
    /// Own the sole FIFO consumer and its accepted pacing state for this stream.
    #[must_use]
    pub fn with_consumer(
        clock: SoloPlaybackClock,
        head: Endpoint<'ring, I, S, ConsumerCursor>,
        packing: UrbPacking,
    ) -> Self {
        Self {
            clock,
            head,
            packing,
        }
    }

    /// Stage one compact URB and retire its FIFO prefix only after acceptance.
    ///
    /// # Errors
    /// A short reservation, FIFO shortage or backend refusal commits no progress.
    pub fn submit_queued<'buf, E>(
        &mut self,
        _transfer: &'buf mut [[u8; 8]],
        _accept: impl FnOnce(&[u32], &'buf mut [[u8; 8]]) -> Result<(), E>,
    ) -> Result<(), PlaybackSubmitError<E>> {
        Err(PlaybackSubmitError::InvalidGrant)
    }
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

    /// Stage one compact URB of whole little-endian stereo frames. The caller
    /// supplies stable, initialized FIFO storage and the producer sequence
    /// observed from that ring. `accept` sees one byte length per consecutive
    /// service interval and only the used prefix of the exclusive reservation.
    ///
    /// `accept` must return normally: `Ok` means the backend accepted this URB
    /// in service order, and `Err` means that no submission occurred. On success
    /// the returned head can be released to the producer. Completion and
    /// retirement of the submitted buffer are separate.
    ///
    /// # Errors
    /// Preparation errors leave the reservation untouched and do not call the
    /// backend. A backend failure leaves the prefix staged but consumes neither
    /// FIFO frames nor clock phase. Retry with a valid reservation.
    pub fn submit<'a, E>(
        &mut self,
        tail: u32,
        fifo: &[[u8; 8]],
        transfer: &'a mut [[u8; 8]],
        accept: impl FnOnce(&[u32], &'a mut [[u8; 8]]) -> Result<(), E>,
    ) -> Result<ConsumerCursor, PlaybackSubmitError<E>> {
        let mut lengths = [0; 4];
        let packets = &mut lengths[..usize::from(self.packing.microframes())];
        let mut next_clock = self.clock;
        let mut total_frames = 0;
        for bytes in &mut *packets {
            let (frames, successor) = next_clock.plan_packet();
            *bytes = frames * 8;
            total_frames += frames as usize;
            next_clock = successor;
        }
        let staged = transfer
            .get_mut(..total_frames)
            .ok_or(PlaybackSubmitError::ShortTransfer)?;
        let next_head = self
            .head
            .read_frames(tail, fifo, staged)
            .ok_or(PlaybackSubmitError::InvalidGrant)?;
        accept(packets, staged).map_err(PlaybackSubmitError::Backend)?;
        self.head = next_head;
        self.clock = next_clock;
        Ok(next_head)
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(98)]
    fn accepted_submission_alone_commits_the_entire_clock_and_cursor() {
        const MAX_CAPACITY: u32 = 97;
        let head = ConsumerCursor {
            sequence: kani::any(),
            slot: kani::any(),
        };
        let tail: u32 = kani::any();
        let clock: SoloPlaybackClock = kani::any();
        let packing: UrbPacking = kani::any();
        let mut stream = SoloPlaybackStream::new(clock, head, packing);
        let mut expected_clock = clock;
        let mut expected_bytes = [0; 4];
        let count = usize::from(packing.microframes());
        let mut total = 0;
        for bytes in &mut expected_bytes[..count] {
            let (frames, next) = expected_clock.plan_packet();
            *bytes = frames * 8;
            total += frames;
            expected_clock = next;
        }

        let storage = [[0; 8]; MAX_CAPACITY as usize];
        let capacity: u32 = kani::any();
        kani::assume(capacity <= MAX_CAPACITY);
        let fifo = &storage[..capacity as usize];
        let mut transfer = [[0; 8]; 96];
        let reserved: usize = kani::any();
        kani::assume(reserved <= transfer.len());
        let backend_ok: bool = kani::any();
        let mut called = false;
        let result = stream.submit(tail, fifo, &mut transfer[..reserved], |lengths, data| {
            called = true;
            assert_eq!(lengths, &expected_bytes[..count]);
            assert_eq!(data.len(), total as usize);
            if backend_ok { Ok(()) } else { Err(()) }
        });
        let used = tail.wrapping_sub(head.sequence);
        let valid = head.slot < capacity && total <= used && used <= capacity;
        let fits = total as usize <= reserved;
        assert_eq!(called, valid && fits);
        if called && backend_ok {
            let next = ConsumerCursor {
                sequence: head.sequence.wrapping_add(total),
                slot: (head.slot + total) % capacity,
            };
            assert_eq!(result, Ok(next));
            assert_eq!(stream.head, next);
            assert_eq!(stream.clock, expected_clock);
        } else {
            let reason = if !fits {
                PlaybackSubmitError::ShortTransfer
            } else if !valid {
                PlaybackSubmitError::InvalidGrant
            } else {
                PlaybackSubmitError::Backend(())
            };
            assert_eq!(result, Err(reason));
            assert_eq!(stream.head, head);
            kani::assert(
                stream.clock == clock,
                "failure preserves fractional clock credit",
            );
        }
        kani::cover!(
            called
                && backend_ok
                && head.sequence > stream.head.sequence
                && head.slot > stream.head.slot
        );
        kani::cover!(called && backend_ok && total == 96);
        kani::cover!(called && !backend_ok && packing == UrbPacking::Four);
        kani::cover!(!called && fits && !valid);
        kani::cover!(!called && !fits && valid);
        kani::cover!(!called && fits && capacity == 0);
    }
}

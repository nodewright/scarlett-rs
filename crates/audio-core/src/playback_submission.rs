//! Serial preparation and acceptance of packed Solo playback URBs.

use crate::spsc::{Endpoint, FrameSlot, SequenceCell};
use crate::{SoloPlaybackClock, packing::UrbPacking, ring::ConsumerCursor};

/// One stream's accepted clock and FIFO position, owned by its submitter.
pub struct SoloPlaybackStream<R = ConsumerCursor> {
    clock: SoloPlaybackClock,
    head: R,
    packing: UrbPacking,
}

struct PackedPlan {
    packet_bytes: [u32; 4],
    frames: usize,
    next_clock: SoloPlaybackClock,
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
    /// `accept` sees one byte length per service interval and the used prefix
    /// of the reservation. It must return normally: `Ok` means accepted in
    /// service order; `Err` means no submission. An accepted buffer remains
    /// the backend's responsibility until completion or acknowledged cancellation.
    ///
    /// # Errors
    /// A short reservation or FIFO shortage leaves the reservation untouched
    /// and skips the backend. A refusal leaves its prefix staged for this
    /// attempt, without advancing the shared head or fractional clock credit.
    pub fn submit_queued<'buf, E>(
        &mut self,
        transfer: &'buf mut [[u8; 8]],
        accept: impl FnOnce(&[u32], &'buf mut [[u8; 8]]) -> Result<(), E>,
    ) -> Result<(), PlaybackSubmitError<E>> {
        self.submit_with(transfer, |reader, packets, data| {
            let staged = reader
                .stage_read(data)
                .ok_or(PlaybackSubmitError::InvalidGrant)?;
            accept(packets, data).map_err(PlaybackSubmitError::Backend)?;
            staged.retire();
            Ok(())
        })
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
        self.submit_with(transfer, |head, packets, data| {
            let next = head
                .read_frames(tail, fifo, data)
                .ok_or(PlaybackSubmitError::InvalidGrant)?;
            accept(packets, data).map_err(PlaybackSubmitError::Backend)?;
            *head = next;
            Ok(next)
        })
    }
}

impl<R> SoloPlaybackStream<R> {
    /// Number of stereo frames needed to stage the next complete URB.
    /// Does not inspect the FIFO or advance the clock. The count stays
    /// valid until the serialized stream accepts a submission.
    #[must_use]
    pub fn next_transfer_frames(&self) -> usize {
        self.plan().frames
    }

    fn plan(&self) -> PackedPlan {
        let mut plan = PackedPlan {
            packet_bytes: [0; 4],
            frames: 0,
            next_clock: self.clock,
        };
        for bytes in &mut plan.packet_bytes[..usize::from(self.packing.microframes())] {
            let (frames, successor) = plan.next_clock.plan_packet();
            *bytes = frames * 8;
            plan.frames += frames as usize;
            plan.next_clock = successor;
        }
        plan
    }

    /// Both FIFO sources share packet planning, reservation bounds and the
    /// commit point for fractional credit.
    fn submit_with<'a, T, E>(
        &mut self,
        transfer: &'a mut [[u8; 8]],
        submit: impl FnOnce(&mut R, &[u32], &'a mut [[u8; 8]]) -> Result<T, PlaybackSubmitError<E>>,
    ) -> Result<T, PlaybackSubmitError<E>> {
        let plan = self.plan();
        let packets = &plan.packet_bytes[..usize::from(self.packing.microframes())];
        let staged = transfer
            .get_mut(..plan.frames)
            .ok_or(PlaybackSubmitError::ShortTransfer)?;
        let accepted = submit(&mut self.head, packets, staged)?;
        self.clock = plan.next_clock;
        Ok(accepted)
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::spsc::FrameEnds;
    use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

    #[kani::proof]
    #[kani::unwind(26)]
    fn queued_submission_protects_the_prefix_until_acceptance() {
        const CAP: usize = 24;
        let sequence: u32 = kani::any();
        let clock: SoloPlaybackClock = kani::any();
        let packing: UrbPacking = kani::any();
        let (mut head, mut tail) = (AtomicU32::new(0), AtomicU32::new(0));
        let mut slots = [const { AtomicU64::new(0) }; CAP];
        let FrameEnds {
            mut producer,
            consumer,
        } = FrameEnds::start(&mut head, &mut tail, &mut slots, sequence).unwrap();
        let used: usize = kani::any();
        kani::assume(used <= CAP);
        let input = [[1; 8]; CAP + 1];
        assert!(producer.try_write(&input[..used]));
        let reserved: usize = kani::any();
        kani::assume(reserved <= CAP);
        let mut transfer = [[0; 8]; CAP];
        let mut stream = SoloPlaybackStream::with_consumer(clock, consumer, packing);
        let mut next_clock = clock;
        let mut frames = 0;
        let count = usize::from(packing.microframes());
        let mut bytes = [0; 4];
        for length in &mut bytes[..count] {
            let (n, next) = next_clock.plan_packet();
            *length = n * 8;
            frames += n as usize;
            next_clock = next;
        }
        assert_eq!(stream.next_transfer_frames(), frames);
        let backend_ok: bool = kani::any();
        let mut called = false;
        let result = stream.submit_queued(&mut transfer[..reserved], |lengths, data| {
            called = true;
            assert_eq!(lengths, &bytes[..count]);
            assert_eq!(data.len(), frames);
            kani::assert(
                !producer.try_write(&input[..CAP - used + 1]),
                "backend still owns its decision; no FIFO space has been released",
            );
            if backend_ok { Ok(()) } else { Err(()) }
        });
        let expected = if frames > reserved {
            Err(PlaybackSubmitError::ShortTransfer)
        } else if frames > used {
            Err(PlaybackSubmitError::InvalidGrant)
        } else if backend_ok {
            Ok(())
        } else {
            Err(PlaybackSubmitError::Backend(()))
        };
        assert_eq!(result, expected);
        assert_eq!(called, frames <= used && frames <= reserved);
        assert_eq!(
            stream.clock,
            if expected.is_ok() { next_clock } else { clock }
        );
        let advanced = if expected.is_ok() { frames as u32 } else { 0 };
        kani::assert(
            head.load(Ordering::Relaxed) == sequence.wrapping_add(advanced),
            "only accepted submissions release the complete head",
        );
        assert_eq!(
            tail.load(Ordering::Relaxed),
            sequence.wrapping_add(used as u32)
        );
        let index: usize = kani::any();
        kani::assume(index < CAP);
        let contents = if called && index < frames { 1 } else { 0 };
        assert_eq!(
            u64::from_le_bytes(transfer[index]),
            u64::from_le_bytes([contents; 8])
        );
        kani::cover!(result.is_ok() && sequence > sequence.wrapping_add(advanced));
        kani::cover!(called && !backend_ok && packing == UrbPacking::Four);
        kani::cover!(matches!(result, Err(PlaybackSubmitError::InvalidGrant)));
        kani::cover!(matches!(result, Err(PlaybackSubmitError::ShortTransfer)));
    }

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
        kani::assert(
            stream.next_transfer_frames() == total as usize,
            "preview matches the full packed group at the current clock phase",
        );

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

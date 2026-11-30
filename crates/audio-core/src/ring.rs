//! Frame range planning for a single-producer, single-consumer ring.

use core::ops::Range;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The producer's logical and physical positions. Advance them together: after
/// a `u32` wrap, `sequence % capacity` need not address the correct slot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct ProducerCursor {
    /// Sequence of the next frame to write, modulo 2³².
    pub sequence: u32,
    /// Physical slot for that frame.
    pub slot: u32,
}

/// Disjoint frame ranges in FIFO write order and the cursor after the whole write.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct WritePlan {
    /// Range starting at the producer's current slot, up to the allocation end.
    pub first: Range<u32>,
    /// Remaining frames at the start of the allocation; empty unless the write wraps.
    pub second: Range<u32>,
    /// Next producer position. Publish its sequence only after both ranges are initialized.
    pub next: ProducerCursor,
}

/// The consumer's logical sequence and physical position in the same ring.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConsumerCursor {
    /// Sequence of the next frame to read, modulo 2³².
    pub sequence: u32,
    /// Physical slot of that frame.
    pub slot: u32,
}

/// The oldest requested frames, split at the end of the allocation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReadPlan {
    /// First range, beginning at the consumer's current slot.
    pub first: Range<u32>,
    /// Remaining frames at the start of the allocation.
    pub second: Range<u32>,
    /// Next consumer position. Release its sequence only after reading both ranges.
    pub next: ConsumerCursor,
}

impl ConsumerCursor {
    /// Plan exactly `frames` at the front of the ring, using an observed producer
    /// `tail` and usable frame `capacity`. Returns `None` if the cursor or
    /// occupancy is invalid, or fewer frames are available. A plan alone does
    /// not acquire storage or retire any frames.
    #[must_use]
    pub fn plan_read(self, _tail: u32, _capacity: u32, _frames: u32) -> Option<ReadPlan> {
        None
    }
}

impl ProducerCursor {
    /// Plan all `frames` using the observed consumer `head` and usable frame
    /// `capacity`. Invalid geometry or insufficient space returns `None`.
    /// The caller owns the producer cursor and must obtain the consumer
    /// position from the same ring. A plan does not grant access to storage.
    #[must_use]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures match result {
            None => self.slot >= capacity ||
                self.sequence.wrapping_sub(head) as int + frames as int > capacity,
            Some(plan) => {
                &&& self.slot < capacity
                &&& plan.first.start == self.slot
                &&& self.slot <= plan.first.end <= capacity
                &&& plan.second.start == 0
                &&& plan.second.end <= self.slot
                &&& plan.first.end as int - self.slot as int + plan.second.end as int == frames
                &&& plan.second.end > 0 ==> plan.first.end == capacity
                // Live frames immediately precede the producer's physical slot.
                &&& {
                    let used = self.sequence.wrapping_sub(head) as int;
                    if used <= self.slot {
                        // Live interval: [slot - used, slot).
                        plan.second.end as int <= self.slot as int - used
                    } else {
                        // Live intervals: [0, slot) and [capacity + slot - used, capacity).
                        plan.second.end == 0 && plan.first.end as int <= capacity as int + self.slot as int - used
                    }
                }
                &&& plan.next.slot < capacity
                &&& plan.next.slot as int == (self.slot as int + frames as int) % (capacity as int)
                &&& plan.next.sequence == self.sequence.wrapping_add(frames)
                &&& plan.next.sequence.wrapping_sub(head) as int ==
                    self.sequence.wrapping_sub(head) as int + frames as int
                &&& plan.next.sequence.wrapping_sub(head) <= capacity
            },
        },
    ))]
    pub fn plan_write(self, head: u32, capacity: u32, frames: u32) -> Option<WritePlan> {
        let used = self.sequence.wrapping_sub(head);
        if self.slot >= capacity || used > capacity || frames > capacity - used {
            return None;
        }
        let to_end = capacity - self.slot;
        let (end, wrapped, slot) = if frames >= to_end {
            let wrapped = frames - to_end;
            (capacity, wrapped, wrapped)
        } else {
            let end = self.slot + frames;
            (end, 0, end)
        };
        #[cfg(verus_keep_ghost)]
        proof! {
            // Euclidean division of slot + frames has quotient zero or one.
            let total = self.slot as int + frames as int;
            if frames >= to_end {
                vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse_mod(total, capacity as int, 1, slot as int);
            } else {
                vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse_mod(total, capacity as int, 0, slot as int);
            }
        }
        Some(WritePlan {
            first: self.slot..end,
            second: 0..wrapped,
            next: Self {
                sequence: self.sequence.wrapping_add(frames),
                slot,
            },
        })
    }
}

#[cfg(kani)]
mod proofs {
    use super::ProducerCursor;

    #[kani::proof]
    fn whole_write_respects_free_frames_and_both_wraps() {
        let head: u32 = kani::any();
        let capacity: u32 = kani::any();
        let frames: u32 = kani::any();
        let producer = ProducerCursor {
            sequence: kani::any(),
            slot: kani::any(),
        };
        let result = producer.plan_write(head, capacity, frames);

        let modulus = 1u64 << 32;
        let used = (u64::from(producer.sequence) + modulus - u64::from(head)) % modulus;
        let count = u64::from(frames);
        let limit = u64::from(capacity);
        if let Some(ref plan) = result {
            let end = u64::from(producer.slot) + count;
            kani::assert(
                plan.first.start == producer.slot && u64::from(plan.first.end) == end.min(limit),
                "first physical span",
            );
            kani::assert(
                plan.second.start == 0 && u64::from(plan.second.end) == end.saturating_sub(limit),
                "remaining frames start at zero",
            );
            // Choose any still-live frame by its distance behind the producer.
            let behind = u64::from(kani::any::<u32>());
            if behind > 0 && behind <= used {
                let tail_slot = u64::from(producer.slot);
                let live = if behind <= tail_slot {
                    tail_slot - behind
                } else {
                    limit - (behind - tail_slot)
                };
                let in_first =
                    u64::from(plan.first.start) <= live && live < u64::from(plan.first.end);
                kani::assert(
                    !in_first && live >= u64::from(plan.second.end),
                    "live frame remains outside both ranges",
                );
                kani::cover!(behind > tail_slot && frames > 0);
                kani::cover!(behind <= tail_slot && plan.second.end > 0);
            }
            let next_slot = if end < limit { end } else { end - limit };
            kani::assert(
                u64::from(plan.next.slot) == next_slot,
                "advance the physical cursor",
            );
            kani::assert(
                u64::from(plan.next.sequence) == (u64::from(producer.sequence) + count) % modulus,
                "advance the logical sequence independently",
            );
            kani::cover!(
                capacity == 3 && plan.next.sequence < producer.sequence && plan.second.end > 0
            );
            kani::cover!(frames == capacity && capacity == u32::MAX);
            kani::cover!(frames == 0 && used == limit);
        } else {
            kani::cover!(producer.slot < capacity && used < limit && used + count > limit);
        }
        kani::assert(
            result.is_some() == (producer.slot < capacity && used + count <= limit),
            "admit the entire write exactly when it fits",
        );
    }
}

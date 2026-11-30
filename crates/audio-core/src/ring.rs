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
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct ConsumerCursor {
    /// Sequence of the next frame to read, modulo 2³².
    pub sequence: u32,
    /// Physical slot of that frame.
    pub slot: u32,
}

/// The oldest requested frames, split at the end of the allocation.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct ReadPlan {
    /// First range, beginning at the consumer's current slot.
    pub first: Range<u32>,
    /// Remaining frames at the start of the allocation.
    pub second: Range<u32>,
    /// Next consumer position. Release its sequence only after reading both ranges.
    pub next: ConsumerCursor,
}

#[cfg(verus_keep_ghost)]
verus! {
    /// Frame `i` in the concatenated ranges occupies `(start + i) % capacity`.
    pub open spec fn fifo_prefix(
        first: Range<u32>, second: Range<u32>, start: u32, capacity: u32, frames: u32,
    ) -> bool {
        let total = start as int + frames as int;
        let first_len = first.end as int - start as int;
        &&& first.start == start && second.start == 0
        &&& first.end as int == if total < capacity { total } else { capacity as int }
        &&& second.end as int == if total < capacity { 0 } else { total - capacity as int }
        &&& forall|i: int| 0 <= i < frames ==>
            #[trigger] ((start as int + i) % (capacity as int)) ==
            if i < first_len { first.start as int + i } else { second.start as int + i - first_len }
    }
}

/// Split one admitted transfer in logical frame order. Both callers first
/// establish `start < capacity` and `frames <= capacity`, so at most one
/// physical wrap is possible even when the sum does not fit in a `u32`.
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires start < capacity, frames <= capacity,
    ensures ({
        let (first, second, next) = out;
        &&& fifo_prefix(first, second, start, capacity, frames)
        &&& next as int == (start as int + frames as int) % (capacity as int)
        &&& next < capacity
    }),
))]
fn split_at_end(start: u32, capacity: u32, frames: u32) -> (Range<u32>, Range<u32>, u32) {
    let to_end = capacity - start;
    let (end, wrapped, next) = if frames >= to_end {
        let wrapped = frames - to_end;
        (capacity, wrapped, wrapped)
    } else {
        let end = start + frames;
        (end, 0, end)
    };
    #[cfg(verus_keep_ghost)]
    proof! {
        use vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse_mod;
        let total = start as int + frames as int;
        if frames >= to_end {
            lemma_fundamental_div_mod_converse_mod(total, capacity as int, 1, next as int);
        } else {
            lemma_fundamental_div_mod_converse_mod(total, capacity as int, 0, next as int);
        }
        assert forall|i: int| 0 <= i < frames implies #[trigger] ((start as int + i) % (capacity as int)) ==
            (if i < end as int - start as int { start as int + i } else { i - (end as int - start as int) }) by {
            let linear = start as int + i;
            if linear < capacity {
                lemma_fundamental_div_mod_converse_mod(linear, capacity as int, 0, linear);
            } else {
                lemma_fundamental_div_mod_converse_mod(linear, capacity as int, 1, linear - capacity as int);
            }
        }
    }
    (start..end, 0..wrapped, next)
}

#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(to)@.len() == from@.len(),
    ensures final(to)@ == from@,
))]
fn copy_span<T: Copy>(to: &mut [T], from: &[T]) {
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= from@.len(), to@.len() == from@.len(),
            forall|j: int| 0 <= j < i ==> to@[j] == #[trigger] from@[j],
        decreases from@.len() - i,
    ))]
    while i < from.len() {
        to[i] = from[i];
        i += 1;
    }
}

impl ConsumerCursor {
    /// Copy exactly `out.len()` frames, oldest first. Use the same ring and peer
    /// observation as [`Self::plan_read`]; keep the slots stable for the read.
    /// Return the next cursor only after the copy. Rejection leaves `out` untouched.
    #[must_use]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures match result {
            None => final(out)@ == old(out)@ && (
                store@.len() > u32::MAX || self.slot >= store@.len() ||
                tail.wrapping_sub(self.sequence) > store@.len() ||
                old(out)@.len() > tail.wrapping_sub(self.sequence)
            ),
            Some(next) => {
                let capacity = store@.len() as int;
                let start = self.slot as int;
                let first = if old(out)@.len() < capacity - start { old(out)@.len() as int } else { capacity - start };
                &&& start < capacity <= u32::MAX
                &&& old(out)@.len() <= tail.wrapping_sub(self.sequence) <= capacity
                &&& next.sequence == self.sequence.wrapping_add(old(out).len() as u32)
                &&& next.slot as int == (start + old(out)@.len() as int) % capacity
                &&& final(out)@ == store@.subrange(start, start + first)
                    + store@.take(old(out)@.len() as int - first)
            }
        },
    ))]
    pub fn read_frames<T: Copy>(self, tail: u32, store: &[T], out: &mut [T]) -> Option<Self> {
        let capacity = u32::try_from(store.len()).ok()?;
        let count = u32::try_from(out.len()).ok()?;
        let plan = self.plan_read(tail, capacity, count)?;
        let first_len = (plan.first.end - plan.first.start) as usize;
        let (leading, trailing) = out.split_at_mut(first_len);
        copy_span(
            leading,
            &store[plan.first.start as usize..plan.first.end as usize],
        );
        copy_span(trailing, &store[..plan.second.end as usize]);
        Some(plan.next)
    }

    /// Plan exactly `frames` at the front of the ring, using an observed producer
    /// `tail` and usable frame `capacity`. Returns `None` if the cursor or
    /// occupancy is invalid, or fewer frames are available. The caller must own
    /// this consumer cursor and observe the producer sequence from the same
    /// ring. A cached tail whose lag fits within current occupancy can only
    /// understate availability. A plan alone does not acquire storage or retire frames.
    #[must_use]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures match result {
            None => self.slot >= capacity || tail.wrapping_sub(self.sequence) > capacity ||
                frames > tail.wrapping_sub(self.sequence),
            Some(plan) => {
                let used = tail.wrapping_sub(self.sequence);
                &&& self.slot < capacity && frames <= used <= capacity
                &&& fifo_prefix(plan.first, plan.second, self.slot, capacity, frames)
                &&& plan.next.slot as int == (self.slot as int + frames as int) % (capacity as int)
                &&& plan.next.slot < capacity && plan.next.sequence == self.sequence.wrapping_add(frames)
                &&& tail.wrapping_sub(plan.next.sequence) as int == used as int - frames as int
            },
        },
    ))]
    pub fn plan_read(self, tail: u32, capacity: u32, frames: u32) -> Option<ReadPlan> {
        let available = tail.wrapping_sub(self.sequence);
        if self.slot >= capacity || available > capacity || frames > available {
            return None;
        }
        let (first, second, slot) = split_at_end(self.slot, capacity, frames);
        Some(ReadPlan {
            first,
            second,
            next: Self {
                sequence: self.sequence.wrapping_add(frames),
                slot,
            },
        })
    }
}

impl ProducerCursor {
    /// Copy a whole packet into exclusively borrowed initialized slots. Use the
    /// same ring and peer observation as [`Self::plan_write`]. Return the next
    /// cursor only after both spans are filled. Rejection leaves `store` untouched.
    #[must_use]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures match result {
            None => final(store)@ == old(store)@ && (
                old(store)@.len() > u32::MAX || self.slot >= old(store)@.len() ||
                self.sequence.wrapping_sub(head) as int + packet@.len() > old(store)@.len()
            ),
            Some(next) => {
                let capacity = old(store)@.len() as int;
                let start = self.slot as int;
                let first = if packet@.len() < capacity - start { packet@.len() as int } else { capacity - start };
                let wrapped = packet@.len() as int - first;
                &&& start < capacity <= u32::MAX
                &&& self.sequence.wrapping_sub(head) as int + packet@.len() <= capacity
                &&& next.sequence == self.sequence.wrapping_add(packet.len() as u32)
                &&& next.slot as int == (start + packet@.len() as int) % capacity
                &&& final(store)@ == packet@.skip(first) + old(store)@.subrange(wrapped, start)
                    + packet@.take(first) + old(store)@.skip(start + first)
            }
        },
    ))]
    pub fn write_frames<T: Copy>(self, head: u32, store: &mut [T], packet: &[T]) -> Option<Self> {
        let capacity = u32::try_from(store.len()).ok()?;
        let count = u32::try_from(packet.len()).ok()?;
        let plan = self.plan_write(head, capacity, count)?;
        let first_len = (plan.first.end - plan.first.start) as usize;
        let (leading, trailing) = packet.split_at(first_len);
        copy_span(
            &mut store[plan.first.start as usize..plan.first.end as usize],
            leading,
        );
        copy_span(&mut store[..plan.second.end as usize], trailing);
        Some(plan.next)
    }

    /// Plan all `frames` using the observed consumer `head` and usable frame
    /// `capacity`. Invalid geometry or insufficient space returns `None`.
    /// The caller owns the producer cursor and must obtain the consumer
    /// position from the same ring. A cached head whose lag fits within current
    /// free space can only understate that space. A plan does not grant access to storage.
    #[must_use]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures match result {
            None => self.slot >= capacity ||
                self.sequence.wrapping_sub(head) as int + frames as int > capacity,
            Some(plan) => {
                &&& self.slot < capacity
                &&& fifo_prefix(plan.first, plan.second, self.slot, capacity, frames)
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
        let (first, second, slot) = split_at_end(self.slot, capacity, frames);
        Some(WritePlan {
            first,
            second,
            next: Self {
                sequence: self.sequence.wrapping_add(frames),
                slot,
            },
        })
    }
}

#[cfg(verus_keep_ghost)]
verus! {

spec fn aligned(head: ConsumerCursor, tail: ProducerCursor, capacity: u32) -> bool {
    let used = tail.sequence.wrapping_sub(head.sequence);
    &&& head.slot < capacity && tail.slot < capacity
    &&& used <= capacity
    &&& tail.slot as int == (head.slot as int + used as int) % (capacity as int)
}

proof fn empty_cursors_align(sequence: u32, slot: u32, capacity: u32)
    requires slot < capacity,
    ensures
        aligned(ConsumerCursor { sequence, slot }, ProducerCursor { sequence, slot }, capacity),
        cache_window(sequence, sequence, capacity, sequence, sequence),
{
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse_mod(slot as int, capacity as int, 0, slot as int);
}

spec fn disjoint(a: Range<u32>, b: Range<u32>) -> bool {
    a.start == a.end || b.start == b.end || a.end <= b.start || b.end <= a.start
}

/// Both owners plan from the same coherent snapshot. They may commit either
/// successful plan, both, or neither. Rejection leaves that cursor in place.
fn check_snapshot(
    head: ConsumerCursor, tail: ProducerCursor, capacity: u32, reads: u32, writes: u32,
) -> (plans: (Option<ReadPlan>, Option<WritePlan>))
    requires aligned(head, tail, capacity),
    ensures ({
        let (read, write) = plans;
        let used = tail.sequence.wrapping_sub(head.sequence) as int;
        let next_head = match read { Some(plan) => plan.next, None => head };
        let next_tail = match write { Some(plan) => plan.next, None => tail };
        &&& read.is_some() == (reads <= used)
        &&& write.is_some() == (used + writes as int <= capacity)
        &&& aligned(next_head, tail, capacity)
        &&& aligned(head, next_tail, capacity)
        &&& aligned(next_head, next_tail, capacity)
        &&& next_tail.sequence.wrapping_sub(next_head.sequence) as int ==
            used - (if read.is_some() { reads as int } else { 0 })
                 + (if write.is_some() { writes as int } else { 0 })
        &&& match (read, write) {
            (Some(r), Some(w)) =>
                disjoint(r.first, w.first) && disjoint(r.first, w.second) &&
                disjoint(r.second, w.first) && disjoint(r.second, w.second),
            _ => true,
        }
    }),
{
    let read = head.plan_read(tail.sequence, capacity, reads);
    let write = tail.plan_write(head.sequence, capacity, writes);
    proof {
        use vstd::arithmetic::div_mod::{lemma_add_mod_noop_right, lemma_fundamental_div_mod_converse_mod};
        let used = tail.sequence.wrapping_sub(head.sequence) as int;
        // The old tail is at head + used, or one capacity earlier.
        // This splits the occupied and free physical spans.
        let end = head.slot as int + used;
        let cap = capacity as int;
        if end < cap {
            lemma_fundamental_div_mod_converse_mod(end, cap, 0, end);
        } else {
            lemma_fundamental_div_mod_converse_mod(end, cap, 1, end - cap);
        }
        // Reducing either cursor before the next advance does not change the
        // final slot modulo capacity. Cover write alone, read alone, and both.
        let consumed = if read.is_some() { reads as int } else { 0 };
        let added = if write.is_some() { writes as int } else { 0 };
        lemma_add_mod_noop_right(added, end, cap);
        lemma_add_mod_noop_right(used - consumed, head.slot as int + consumed, cap);
        lemma_add_mod_noop_right(used - consumed + added, head.slot as int + consumed, cap);
    }
    (read, write)
}

// A caller can reuse an older tail that has not fallen behind its own head,
// and an older head that makes the ring appear no more than completely full.
spec fn cache_window(head: u32, tail: u32, capacity: u32, seen_head: u32, seen_tail: u32) -> bool {
    let used = tail.wrapping_sub(head) as int;
    &&& tail.wrapping_sub(seen_tail) <= used
    &&& head.wrapping_sub(seen_head) as int + used <= capacity
}

proof fn refresh_cached_observations(
    head: u32, tail: u32, capacity: u32, seen_head: u32, seen_tail: u32,
    head_progress: u32, tail_progress: u32,
)
    requires
        cache_window(head, tail, capacity, seen_head, seen_tail),
        head_progress <= head.wrapping_sub(seen_head),
        tail_progress <= tail.wrapping_sub(seen_tail),
    ensures ({
        let refreshed_head = seen_head.wrapping_add(head_progress);
        let refreshed_tail = seen_tail.wrapping_add(tail_progress);
        &&& cache_window(head, tail, capacity, refreshed_head, refreshed_tail)
        &&& head.wrapping_sub(refreshed_head) as int == head.wrapping_sub(seen_head) as int - head_progress
        &&& tail.wrapping_sub(refreshed_tail) as int == tail.wrapping_sub(seen_tail) as int - tail_progress
    }),
{}

type Plans = (Option<ReadPlan>, Option<WritePlan>);

/// Compare the real planners at the cached and current observations. Only
/// accepted cached plans advance their owners; both caches then stay put.
fn check_cached_plans(
    head: ConsumerCursor, tail: ProducerCursor, capacity: u32,
    seen_head: u32, seen_tail: u32, reads: u32, writes: u32,
) -> (result: (Plans, Plans))
    requires cache_window(head.sequence, tail.sequence, capacity, seen_head, seen_tail),
    ensures ({
        let ((read, write), (fresh_read, fresh_write)) = result;
        let used = tail.sequence.wrapping_sub(head.sequence) as int;
        let head_lag = head.sequence.wrapping_sub(seen_head) as int;
        let tail_lag = tail.sequence.wrapping_sub(seen_tail) as int;
        let next_head = match read { Some(plan) => plan.next.sequence, None => head.sequence };
        let next_tail = match write { Some(plan) => plan.next.sequence, None => tail.sequence };
        let consumed = if read.is_some() { reads as int } else { 0 };
        let added = if write.is_some() { writes as int } else { 0 };
        &&& read.is_some() == (head.slot < capacity && reads <= used - tail_lag)
        &&& write.is_some() == (tail.slot < capacity && used + head_lag + writes as int <= capacity)
        &&& read.is_some() ==> read == fresh_read
        &&& write.is_some() ==> write == fresh_write
        &&& next_tail.wrapping_sub(next_head) as int == used - consumed + added
        &&& next_head.wrapping_sub(seen_head) as int == head_lag + consumed
        &&& next_tail.wrapping_sub(seen_tail) as int == tail_lag + added
        &&& cache_window(next_head, next_tail, capacity, seen_head, seen_tail)
    }),
{
    let read = head.plan_read(seen_tail, capacity, reads);
    let write = tail.plan_write(seen_head, capacity, writes);
    let fresh_read = head.plan_read(tail.sequence, capacity, reads);
    let fresh_write = tail.plan_write(head.sequence, capacity, writes);
    ((read, write), (fresh_read, fresh_write))
}

}

#[cfg(verus_keep_ghost)]
verus! {
    // Compose the shipped methods, with an arbitrary initial physical slot,
    // counter and initialized backing store. No concurrent owner participates.
    fn empty_ring_roundtrip<T: Copy>(cursor: ProducerCursor, store: &mut [T], packet: &[T], out: &mut [T])
        requires
            cursor.slot < old(store)@.len() <= u32::MAX,
            packet@.len() <= old(store)@.len(),
            old(out)@.len() == packet@.len(),
        ensures final(out)@ == packet@,
    {
        let consumer = ConsumerCursor { sequence: cursor.sequence, slot: cursor.slot };
        let next = cursor.write_frames(cursor.sequence, store, packet).unwrap();
        let done = consumer.read_frames(next.sequence, store, out).unwrap();
        assert(done.sequence == next.sequence && done.slot == next.slot);
        assert(out@ =~= packet@);
    }
}

#[cfg(kani)]
mod proofs {
    use super::{ConsumerCursor, ProducerCursor};

    // Independent oracle: a coherent producer is `used` physical frames ahead
    // of the consumer. Widen the sum before subtracting the capacity at wrap.
    fn slot_ahead(start: u32, used: u32, capacity: u32) -> u64 {
        let end = u64::from(start) + u64::from(used);
        if end >= u64::from(capacity) {
            end - u64::from(capacity)
        } else {
            end
        }
    }

    #[kani::proof]
    #[kani::unwind(9)] // includes the eight-byte output comparison
    fn three_slot_copies_preserve_fifo_data_or_reject_without_change() {
        let sequence: u32 = kani::any();
        let slot: u32 = kani::any();
        let peer: u32 = kani::any();
        let before: [u16; 3] = kani::any();
        let packet: [u16; 4] = kani::any();
        let n: usize = kani::any();
        kani::assume(n <= packet.len());
        let mut slots = before;
        let producer = ProducerCursor { sequence, slot };
        let write = producer.write_frames(peer, &mut slots, &packet[..n]);
        let used = u64::from(sequence.wrapping_sub(peer));
        let fits = slot < 3 && used + n as u64 <= 3;
        kani::assert(write.is_some() == fits, "whole write admission");
        let mut expected = before;
        if fits {
            for i in 0..n {
                expected[(slot as usize + i) % 3] = packet[i];
            }
        }
        kani::assert(
            slots == expected,
            "exact slot contents after accepted or rejected write",
        );

        let consumer = ConsumerCursor { sequence, slot };
        let mut out = packet;
        let read = consumer.read_frames(peer, &before, &mut out[..n]);
        let available = peer.wrapping_sub(sequence);
        let readable = slot < 3 && available <= 3 && n <= available as usize;
        kani::assert(read.is_some() == readable, "whole read admission");
        let mut expected_out = packet;
        if readable {
            for i in 0..n {
                expected_out[i] = before[(slot as usize + i) % 3];
            }
        }
        kani::assert(
            out == expected_out,
            "exact output after accepted or rejected read",
        );
        kani::cover!(sequence == u32::MAX && slot == 2 && n == 2 && write.is_some());
        kani::cover!(sequence == u32::MAX && slot == 2 && n == 2 && read.is_some());
        kani::cover!(slot < 3 && n == 4 && write.is_none() && read.is_none());
    }

    #[kani::proof]
    fn cached_plans_reject_conservatively() {
        let capacity: u32 = kani::any();
        let used: u32 = kani::any();
        let head = ConsumerCursor {
            sequence: kani::any(),
            slot: kani::any(),
        };
        kani::assume(head.slot < capacity && used <= capacity);
        let tail = ProducerCursor {
            sequence: head.sequence.wrapping_add(used),
            slot: u32::try_from(slot_ahead(head.slot, used, capacity)).unwrap(),
        };
        let free = capacity - used;
        let head_lag: u32 = kani::any();
        let tail_lag: u32 = kani::any();
        kani::assume(head_lag <= free && tail_lag <= used);
        let reads: u32 = kani::any();
        let writes: u32 = kani::any();
        let read = head.plan_read(tail.sequence.wrapping_sub(tail_lag), capacity, reads);
        let write = tail.plan_write(head.sequence.wrapping_sub(head_lag), capacity, writes);
        kani::assert(
            read.is_some() == (reads <= used - tail_lag),
            "cached readable frames",
        );
        kani::assert(
            write.is_some() == (writes <= free - head_lag),
            "cached writable frames",
        );
        kani::assert(
            read.is_none() || read == head.plan_read(tail.sequence, capacity, reads),
            "accepted read equals fresh plan",
        );
        kani::assert(
            write.is_none() || write == tail.plan_write(head.sequence, capacity, writes),
            "accepted write equals fresh plan",
        );
        kani::cover!(reads <= used && read.is_none() && writes <= free && write.is_none());
        kani::cover!(
            tail.sequence < head.sequence
                && reads > 0
                && writes > 0
                && read.is_some()
                && write.is_some()
                && tail_lag > 0
                && head_lag > 0
        );
    }

    #[kani::proof]
    fn same_snapshot_keeps_reads_and_writes_disjoint() {
        let capacity: u32 = kani::any();
        let used: u32 = kani::any();
        let head = ConsumerCursor {
            sequence: kani::any(),
            slot: kani::any(),
        };
        kani::assume(head.slot < capacity && used <= capacity);
        let tail = ProducerCursor {
            sequence: head.sequence.wrapping_add(used),
            slot: u32::try_from(slot_ahead(head.slot, used, capacity)).unwrap(),
        };
        let reads: u32 = kani::any();
        let writes: u32 = kani::any();
        let read = head.plan_read(tail.sequence, capacity, reads);
        let write = tail.plan_write(head.sequence, capacity, writes);
        kani::assert(
            read.is_some() == (reads <= used),
            "admit exactly the available prefix",
        );
        kani::assert(
            write.is_some() == (writes <= capacity - used),
            "admit exactly within free space",
        );
        if let (Some(read), Some(write)) = (&read, &write) {
            let slot: u32 = kani::any();
            let reading = read.first.contains(&slot) || read.second.contains(&slot);
            let writing = write.first.contains(&slot) || write.second.contains(&slot);
            kani::assert(
                !(reading && writing),
                "a slot cannot be in both accepted plans",
            );
            kani::cover!(
                reads > 0 && writes > 0 && read.second.end > 0 && tail.sequence < head.sequence
            );
            kani::cover!(
                reads > 0
                    && writes > 0
                    && write.second.end > 0
                    && write.next.sequence < tail.sequence
            );
        }
        let next_head = read.map_or(head, |plan| plan.next);
        let next_tail = write.map_or(tail, |plan| plan.next);
        let remaining = if reads <= used { used - reads } else { used };
        let occupied = if writes <= capacity - used {
            remaining + writes
        } else {
            remaining
        };
        kani::assert(
            next_tail.sequence.wrapping_sub(next_head.sequence) == occupied,
            "exact paired occupancy",
        );
        kani::assert(
            u64::from(next_tail.slot) == slot_ahead(next_head.slot, occupied, capacity),
            "paired physical slots stay aligned",
        );
        kani::cover!(capacity == u32::MAX && used == capacity && reads == capacity && writes == 0);
    }

    #[kani::proof]
    fn exact_read_visits_each_requested_frame_in_order() {
        let consumer = ConsumerCursor {
            sequence: kani::any(),
            slot: kani::any(),
        };
        let tail: u32 = kani::any();
        let capacity: u32 = kani::any();
        let frames: u32 = kani::any();
        let modulus = 1u64 << 32;
        let available = (u64::from(tail) + modulus - u64::from(consumer.sequence)) % modulus;
        let limit = u64::from(capacity);
        let count = u64::from(frames);
        let result = consumer.plan_read(tail, capacity, frames);
        kani::assert(
            result.is_some()
                == (consumer.slot < capacity && available <= limit && count <= available),
            "exact read requires sufficient valid occupancy",
        );
        if let Some(plan) = result {
            let start = u64::from(consumer.slot);
            kani::assert(
                plan.first.start == consumer.slot
                    && u64::from(plan.first.end) == (start + count).min(limit)
                    && plan.second.start == 0
                    && u64::from(plan.second.end) == (start + count).saturating_sub(limit),
                "read spans have exactly the requested length",
            );
            let index = u64::from(kani::any::<u32>());
            if index < count {
                let first_len = u64::from(plan.first.end - plan.first.start);
                let slot = if index < first_len {
                    u64::from(plan.first.start) + index
                } else {
                    u64::from(plan.second.start) + (index - first_len)
                };
                let linear = start + index;
                let expected = if linear >= limit {
                    linear - limit
                } else {
                    linear
                };
                kani::assert(
                    slot == expected && slot < limit,
                    "frame at arbitrary FIFO offset",
                );
                kani::cover!(index >= first_len && plan.next.sequence < consumer.sequence);
            }
            let next = start + count;
            kani::assert(
                u64::from(plan.next.slot) == if next >= limit { next - limit } else { next },
                "read cursor points to the first remaining slot",
            );
            kani::assert(
                u64::from(plan.next.sequence) == (u64::from(consumer.sequence) + count) % modulus
                    && u64::from(tail.wrapping_sub(plan.next.sequence)) == available - count,
                "only the consumed prefix retires",
            );
            kani::cover!(count == 0 && available == 0);
            kani::cover!(capacity == u32::MAX && count == limit);
        } else {
            kani::cover!(consumer.slot < capacity && available < limit && count == available + 1);
        }
    }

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

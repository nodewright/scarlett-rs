//! Proof driver for the production ring cursors.

#[path = "../../crates/audio-core/src/ring.rs"]
pub mod ring;

use core::ops::Range;
use ring::{ConsumerCursor, ProducerCursor, ReadPlan, WritePlan};
use vstd::arithmetic::div_mod::{lemma_add_mod_noop_right, lemma_fundamental_div_mod_converse_mod};
use vstd::prelude::*;

verus! {

spec fn aligned(head: ConsumerCursor, tail: ProducerCursor, capacity: u32) -> bool {
    let used = tail.sequence.wrapping_sub(head.sequence);
    &&& head.slot < capacity && tail.slot < capacity
    &&& used <= capacity
    &&& tail.slot as int == (head.slot as int + used as int) % (capacity as int)
}

proof fn empty_cursors_align(sequence: u32, slot: u32, capacity: u32)
    requires slot < capacity,
    ensures aligned(ConsumerCursor { sequence, slot }, ProducerCursor { sequence, slot }, capacity),
{
    lemma_fundamental_div_mod_converse_mod(slot as int, capacity as int, 0, slot as int);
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
        let used = tail.sequence.wrapping_sub(head.sequence) as int;
        // The old tail is in one of two intervals: at head + used, or one
        // capacity earlier. This splits the occupied and free physical spans.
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

}

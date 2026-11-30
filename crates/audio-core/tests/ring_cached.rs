use audio_core::ring::{ConsumerCursor, ProducerCursor};

#[test]
fn cached_positions_can_refuse_but_do_not_move_an_accepted_transfer() {
    // Capacity 3, occupied physical slots 2 and 0. Both sequence and slot wrap.
    let head = ConsumerCursor {
        sequence: u32::MAX,
        slot: 2,
    };
    let tail = ProducerCursor {
        sequence: 1,
        slot: 1,
    };
    let cached_tail = 0; // one frame behind the current tail
    let cached_head = u32::MAX - 1; // one free frame has not yet been observed
    assert!(head.plan_read(cached_tail, 3, 2).is_none());
    assert!(head.plan_read(tail.sequence, 3, 2).is_some());
    assert!(tail.plan_write(cached_head, 3, 1).is_none());
    assert!(tail.plan_write(head.sequence, 3, 1).is_some());

    let read = head.plan_read(cached_tail, 3, 1).unwrap();
    assert_eq!(Some(read.clone()), head.plan_read(tail.sequence, 3, 1));
    // Refresh to the previous head, still one behind the consumer after its read.
    let write = tail.plan_write(head.sequence, 3, 1).unwrap();
    assert_eq!(
        Some(write.clone()),
        tail.plan_write(read.next.sequence, 3, 1)
    );
    assert_eq!(write.next.sequence.wrapping_sub(read.next.sequence), 2);
}

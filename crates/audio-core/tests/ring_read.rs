use audio_core::ring::{ConsumerCursor, ProducerCursor, ReadPlan};

#[test]
fn exact_reads_return_the_oldest_frames_across_both_wraps() {
    let head = ConsumerCursor {
        sequence: u32::MAX - 1,
        slot: 2,
    };
    let tail = ProducerCursor {
        sequence: head.sequence,
        slot: head.slot,
    };
    let mut storage = [0; 3];
    let write = tail.plan_write(head.sequence, 3, 3).unwrap();
    for (slot, frame) in write.first.chain(write.second).zip([10, 20, 30]) {
        storage[slot as usize] = frame;
    }
    let tail = write.next;
    let first = head.plan_read(tail.sequence, 3, 2);
    assert_eq!(
        first,
        Some(ReadPlan {
            first: 2..3,
            second: 0..1,
            next: ConsumerCursor {
                sequence: 0,
                slot: 1
            },
        }),
        "read the oldest complete prefix across both wraps"
    );
    let first = first.unwrap();
    let frames: Vec<_> = first
        .first
        .chain(first.second)
        .map(|i| storage[i as usize])
        .collect();
    assert_eq!(frames, [10, 20]);
    let head = first.next;
    assert_eq!(head.plan_read(tail.sequence, 3, 2), None); // only 30 is available

    // Refill the two released slots; 30 must still precede the new frames.
    let write = tail.plan_write(head.sequence, 3, 2).unwrap();
    for (slot, frame) in write.first.chain(write.second).zip([40, 50]) {
        storage[slot as usize] = frame;
    }
    let read = head.plan_read(write.next.sequence, 3, 3).unwrap();
    let frames: Vec<_> = read
        .first
        .chain(read.second)
        .map(|i| storage[i as usize])
        .collect();
    assert_eq!(frames, [30, 40, 50]);
    let empty = read.next;
    assert_eq!(empty.plan_read(write.next.sequence, 3, 1), None);
    assert_eq!(
        empty.plan_read(write.next.sequence, 3, 0),
        Some(ReadPlan {
            first: empty.slot..empty.slot,
            second: 0..0,
            next: empty
        })
    );
    assert_eq!(
        empty.plan_read(write.next.sequence.wrapping_add(4), 3, 0),
        None
    );
    assert_eq!(empty.plan_read(write.next.sequence, empty.slot, 0), None);
    assert_eq!(empty.plan_read(write.next.sequence, 0, 0), None);
}

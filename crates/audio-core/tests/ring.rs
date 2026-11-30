use audio_core::ring::{ProducerCursor, WritePlan};

#[test]
fn whole_packet_ranges_survive_independent_sequence_and_slot_wraps() {
    let cursor = ProducerCursor {
        sequence: u32::MAX,
        slot: 2,
    };
    let plan = cursor.plan_write(u32::MAX, 3, 2);
    assert_eq!(
        plan,
        Some(WritePlan {
            first: 2..3,
            second: 0..1,
            next: ProducerCursor {
                sequence: 1,
                slot: 1
            },
        }),
        "whole packet splits at the physical end even when the sequence wraps"
    );
    let next = plan.unwrap().next;
    // MAX % 3 and 0 % 3 are both zero. Two live frames must use different slots.
    let near_wrap = ProducerCursor {
        sequence: u32::MAX,
        slot: 0,
    };
    let first = near_wrap.plan_write(u32::MAX, 3, 1).unwrap();
    let second = first.next.plan_write(u32::MAX, 3, 1).unwrap();
    assert_eq!(first.first, 0..1);
    assert_eq!(second.first, 1..2);
    assert_eq!(next.plan_write(u32::MAX, 3, 2), None);
    assert_eq!(
        next.plan_write(u32::MAX, 3, 1),
        Some(WritePlan {
            first: 1..2,
            second: 0..0,
            next: ProducerCursor {
                sequence: 2,
                slot: 2
            },
        })
    );

    let full = ProducerCursor {
        sequence: 2,
        slot: 2,
    };
    assert_eq!(full.plan_write(u32::MAX, 3, 1), None);
    assert_eq!(
        full.plan_write(u32::MAX, 3, 0),
        Some(WritePlan {
            first: 2..2,
            second: 0..0,
            next: full
        })
    );
    assert_eq!(cursor.plan_write(u32::MAX, 2, 0), None); // slot outside allocation
    assert_eq!(full.plan_write(u32::MAX - 1, 3, 0), None); // distance exceeds capacity
    assert_eq!(full.plan_write(2, 0, 0), None);

    let large = ProducerCursor {
        sequence: 0,
        slot: u32::MAX - 1,
    };
    assert_eq!(
        large.plan_write(0, u32::MAX, u32::MAX),
        Some(WritePlan {
            first: u32::MAX - 1..u32::MAX,
            second: 0..u32::MAX - 1,
            next: ProducerCursor {
                sequence: u32::MAX,
                slot: u32::MAX - 1
            },
        })
    );
}

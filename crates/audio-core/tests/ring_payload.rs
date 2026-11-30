use audio_core::ring::{ConsumerCursor, ProducerCursor};

#[test]
fn a_whole_write_wraps_around_the_older_live_frame() {
    let tail = ProducerCursor {
        sequence: u32::MAX,
        slot: 2,
    };
    let head = u32::MAX - 1;
    let mut slots = [[0, 0], [20, -20], [0, 0]];
    let packet = [[30, -30], [40, -40]];
    assert_eq!(
        tail.write_frames(head, &mut slots, &packet),
        Some(ProducerCursor {
            sequence: 1,
            slot: 1
        }),
        "commit both halves of the packet"
    );
    assert_eq!(slots, [[40, -40], [20, -20], [30, -30]]);
    let full = ProducerCursor {
        sequence: 1,
        slot: 1,
    };
    let before = slots;
    assert_eq!(full.write_frames(head, &mut slots, &packet), None);
    assert_eq!(slots, before);
    assert_eq!(full.write_frames(head, &mut slots, &[]), Some(full));
    assert_eq!(slots, before);
}

#[test]
fn an_exact_read_copies_fifo_order_or_leaves_output_untouched() {
    let consumer = ConsumerCursor {
        sequence: u32::MAX - 1,
        slot: 1,
    };
    let slots = [[40, -40], [20, -20], [30, -30]];
    let mut out = [[-1, -1]; 3];
    assert_eq!(consumer.read_frames(0, &slots, &mut out), None); // only two available
    assert_eq!(out, [[-1, -1]; 3]);
    assert_eq!(
        consumer.read_frames(1, &slots, &mut out),
        Some(ConsumerCursor {
            sequence: 1,
            slot: 1
        }),
        "copy exactly the oldest frames"
    );
    assert_eq!(out, [[20, -20], [30, -30], [40, -40]]);
}

#[test]
fn packet_boundaries_survive_interleaved_sequential_transfers() {
    let mut head = ConsumerCursor {
        sequence: u32::MAX,
        slot: 2,
    };
    let mut tail = ProducerCursor {
        sequence: head.sequence,
        slot: head.slot,
    };
    let mut slots = [0; 3];
    assert_eq!(head.read_frames(tail.sequence, &slots, &mut []), Some(head));
    tail = tail
        .write_frames(head.sequence, &mut slots, &[10, 20])
        .unwrap();
    let mut first = [0];
    head = head.read_frames(tail.sequence, &slots, &mut first).unwrap();
    assert_eq!(first, [10]);
    tail = tail
        .write_frames(head.sequence, &mut slots, &[30, 40])
        .unwrap();
    let mut rest = [0; 3];
    head = head.read_frames(tail.sequence, &slots, &mut rest).unwrap();
    assert_eq!(rest, [20, 30, 40]);
    assert_eq!((head.sequence, head.slot), (tail.sequence, tail.slot));
}

#[cfg(target_pointer_width = "64")]
#[test]
fn oversized_zero_sized_frame_slices_are_rejected() {
    const TOO_LONG: usize = u32::MAX as usize + 1;
    let mut many = [(); TOO_LONG];
    let head = ConsumerCursor {
        sequence: 0,
        slot: 0,
    };
    let tail = ProducerCursor {
        sequence: 0,
        slot: 0,
    };
    assert_eq!(head.read_frames(0, &many, &mut []), None);
    assert_eq!(head.read_frames(1, &[()], &mut many), None);
    assert_eq!(tail.write_frames(0, &mut many, &[]), None);
    assert_eq!(tail.write_frames(0, &mut [()], &many), None);
}

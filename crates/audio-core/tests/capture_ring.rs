use audio_core::{
    capture::{CapturePacket, copy_capture_packets},
    ring::{ConsumerCursor, ProducerCursor},
};

#[test]
fn a_consumer_can_read_only_the_delivered_frames_after_a_wrap() {
    const FRAME: usize = 8;
    const CAPACITY: u32 = 5;
    let head = ConsumerCursor {
        sequence: u32::MAX - 1,
        slot: 3,
    };
    let tail = ProducerCursor {
        sequence: u32::MAX,
        slot: 4,
    };
    let mut ring = [0xee; CAPACITY as usize * FRAME];
    ring[3 * FRAME..4 * FRAME].fill(0xab); // One unread frame precedes the grant.
    let grant = tail.plan_write(head.sequence, CAPACITY, 4).unwrap();
    let split = grant.first.start as usize * FRAME;
    let (low, high) = ring.split_at_mut(split);
    let first = &mut high[..grant.first.len() * FRAME];
    let second = &mut low[..grant.second.len() * FRAME];

    let transfer: Vec<u8> = (0..48).collect();
    let good = CapturePacket {
        offset: 0,
        requested_length: 16,
        actual_length: 16,
        status: 0,
    };
    let packets = [
        CapturePacket { status: -1, ..good },
        CapturePacket { offset: 16, ..good },
    ];
    let stride = u32::try_from(FRAME).unwrap();
    let result = copy_capture_packets(&packets, &transfer, stride, 200, (first, second));
    assert_eq!(
        (result.copied_bytes, result.dropped_packets),
        (2 * FRAME, 1)
    );
    let delivered = u32::try_from(result.copied_bytes / FRAME).unwrap();
    let published = tail
        .plan_write(head.sequence, CAPACITY, delivered)
        .unwrap()
        .next;
    let read = head.plan_read(published.sequence, CAPACITY, 3).unwrap();
    assert!(head.plan_read(published.sequence, CAPACITY, 4).is_none());
    let bytes =
        |frames: core::ops::Range<u32>| frames.start as usize * FRAME..frames.end as usize * FRAME;
    let received = [&ring[bytes(read.first)], &ring[bytes(read.second)]].concat();
    assert_eq!(&received[..FRAME], &[0xab; FRAME]);
    assert_eq!(&received[FRAME..], &transfer[16..32]);
    assert_eq!(&ring[FRAME..3 * FRAME], &[0xee; 2 * FRAME]);
}

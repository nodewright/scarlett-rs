use audio_core::{capture::CapturePacket, spsc::FrameEnds};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

fn packet(offset: usize, requested_length: u32, actual_length: u32) -> CapturePacket {
    CapturePacket {
        offset,
        requested_length,
        actual_length,
        status: 0,
    }
}

#[test]
fn publish_only_whole_completed_solo_packets_into_the_shared_fifo() {
    let (mut head, mut tail) = (AtomicU32::new(0), AtomicU32::new(0));
    let mut slots = [const { AtomicU64::new(u64::MAX) }; 4];
    let FrameEnds {
        mut producer,
        mut consumer,
    } = FrameEnds::start(&mut head, &mut tail, &mut slots, u32::MAX - 3).unwrap();
    assert!(producer.try_write(&[[9; 8]; 3]));
    assert!(consumer.try_read(&mut [[0; 8]; 2]));
    let transfer: [u8; 41] = core::array::from_fn(|i| u8::try_from(i).unwrap());
    // At physical slot 3: a short packet begins at an unaligned byte offset
    // and crosses both the physical boundary and the u32 publication wrap.
    assert_eq!(
        packet(1, 23, 16).publish_solo(&transfer, 32, &mut producer),
        Some(16),
        "publish the actual whole-frame prefix from its submitted slot"
    );
    for rejected in [
        packet(1, 16, 16),        // only one frame free
        packet(0, 4, 8),          // spills into the next descriptor
        packet(1, 16, 7),         // partial frame
        packet(0, 33, 8),         // reservation exceeds endpoint
        packet(34, 8, 0),         // even an empty completion needs a valid slot
        packet(usize::MAX, 8, 8), // overflowing offset
        CapturePacket {
            status: -18,
            ..packet(1, 8, 8)
        },
    ] {
        assert_eq!(rejected.publish_solo(&transfer, 32, &mut producer), None);
    }
    assert_eq!(
        packet(33, 8, 8).publish_solo(&transfer, 32, &mut producer),
        Some(8)
    );
    assert_eq!(
        packet(41, 0, 0).publish_solo(&transfer, 32, &mut producer),
        Some(0)
    );
    assert_eq!(
        packet(33, 8, 8).publish_solo(&transfer, 32, &mut producer),
        None
    );
    let mut delivered = [[0xff; 8]; 4];
    assert!(consumer.try_read(&mut delivered));
    assert_eq!(delivered[0], [9; 8]);
    assert_eq!(delivered[1], transfer[1..9]);
    assert_eq!(delivered[2], transfer[9..17]);
    assert_eq!(delivered[3], transfer[33..41]);
    assert!(!consumer.try_read(&mut delivered[..1]));
    assert_eq!(tail.load(Ordering::Relaxed), 2);
}

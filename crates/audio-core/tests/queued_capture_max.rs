use audio_core::{capture::CapturePacket, spsc::FrameEnds};
use std::sync::atomic::{AtomicU32, AtomicU64};

#[test]
fn largest_solo_packet_retries_after_a_consumer_frees_one_frame() {
    let (mut head, mut tail) = (AtomicU32::new(0), AtomicU32::new(0));
    let mut slots = [const { AtomicU64::new(0xee) }; 25];
    let mut ends = FrameEnds::start(&mut head, &mut tail, &mut slots, u32::MAX - 12).unwrap();
    assert!(ends.producer.try_write(&[[99; 8]]));
    let transfer: [u8; 201] = core::array::from_fn(|i| u8::try_from(i).unwrap());
    let packet = CapturePacket {
        offset: 1,
        requested_length: 200,
        actual_length: 200,
        status: 0,
    };
    assert_eq!(
        packet.publish_solo(&transfer, 200, &mut ends.producer),
        None
    );
    let mut first = [[0; 8]];
    assert!(ends.consumer.try_read(&mut first));
    assert_eq!(first, [[99; 8]]);
    assert_eq!(
        packet.publish_solo(&transfer, 200, &mut ends.producer),
        Some(200)
    );
    let mut frames = [[0xee; 8]; 25];
    assert!(ends.consumer.try_read(&mut frames));
    assert_eq!(frames.as_flattened(), &transfer[1..]);
}

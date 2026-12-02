use audio_core::spsc::FrameEnds;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

#[test]
fn borrowed_roles_move_only_complete_packets_across_both_wraps() {
    let (mut head, mut tail) = (AtomicU32::new(77), AtomicU32::new(88));
    let mut slots = [const { AtomicU64::new(0) }; 3];
    let FrameEnds {
        mut producer,
        mut consumer,
    } = FrameEnds::start(&mut head, &mut tail, &mut slots, u32::MAX - 1).unwrap();
    assert!(
        producer.try_write(&[[1; 8], [2; 8]]),
        "publish a whole packet into the empty ring"
    );
    assert!(!producer.try_write(&[[7; 8], [8; 8]]));
    let mut short = [[99; 8]; 3];
    assert!(!consumer.try_read(&mut short));
    assert_eq!(short, [[99; 8]; 3]);
    let mut first = [[0; 8]; 1];
    assert!(consumer.try_read(&mut first));
    assert_eq!(first, [[1; 8]]);
    let pattern = [0, 1, 2, 3, 0x80, 0x81, 0xfe, 0xff];
    assert!(producer.try_write(&[[3; 8], pattern]));
    assert!(producer.try_write(&[]));
    assert!(consumer.try_read(&mut short));
    assert_eq!(short, [[2; 8], [3; 8], pattern]);
    assert!(consumer.try_read(&mut []));
    assert!(!consumer.try_read(&mut first));
    assert_eq!(head.load(Ordering::Relaxed), 2);
    assert_eq!(tail.load(Ordering::Relaxed), 2);
}

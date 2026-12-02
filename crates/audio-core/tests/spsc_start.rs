use audio_core::spsc::{FrameEnds, FrameSlot};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

#[test]
fn start_requires_capacity_and_resets_only_at_quiescence() {
    let mut head = AtomicU32::new(42);
    let mut tail = AtomicU32::new(99);
    let mut empty: [AtomicU64; 0] = [];
    assert!(FrameEnds::start(&mut head, &mut tail, &mut empty, 1).is_none());
    assert_eq!(
        (head.load(Ordering::Relaxed), tail.load(Ordering::Relaxed)),
        (42, 99)
    );
    let mut slots = [AtomicU64::new(17)];
    let mut first = FrameEnds::start(&mut head, &mut tail, &mut slots, 0).unwrap();
    std::thread::scope(|scope| {
        scope
            .spawn(move || assert!(first.producer.try_write(&[[9; 8]])))
            .join()
            .unwrap();
    });
    let mut fresh = FrameEnds::start(&mut head, &mut tail, &mut slots, 10).unwrap();
    assert!(!fresh.consumer.try_read(&mut [[0; 8]]));
    assert_eq!(
        (head.load(Ordering::Relaxed), tail.load(Ordering::Relaxed)),
        (10, 10)
    );
}

#[cfg(target_pointer_width = "64")]
#[test]
fn reject_unrepresentable_frame_counts_before_transfer() {
    struct Empty;
    impl FrameSlot for Empty {
        type Frame = ();
        fn read(&self) {}
        fn write(&self, (): ()) {}
    }
    const LONG: usize = u32::MAX as usize + 1;
    let mut head = AtomicU32::new(41);
    let mut tail = AtomicU32::new(43);
    assert!(FrameEnds::start(&mut head, &mut tail, &mut [const { Empty }; LONG], 0).is_none());
    assert_eq!(
        (head.load(Ordering::Relaxed), tail.load(Ordering::Relaxed)),
        (41, 43)
    );
    let mut slots = [Empty];
    let mut ends = FrameEnds::start(&mut head, &mut tail, &mut slots, 42).unwrap();
    assert!(!ends.producer.try_write(&[(); LONG]));
    assert!(!ends.consumer.try_read(&mut [(); LONG]));
    assert_eq!(
        (head.load(Ordering::Relaxed), tail.load(Ordering::Relaxed)),
        (42, 42)
    );
}

use audio_core::{
    SoloPlaybackClock,
    packing::UrbPacking,
    playback_submission::{PlaybackSubmitError, SoloPlaybackStream},
    spsc::FrameEnds,
};
use std::sync::atomic::{AtomicU32, AtomicU64};

#[test]
fn largest_urb_requires_the_whole_reservation_and_fifo_prefix() {
    let (mut h, mut t) = (AtomicU32::new(0), AtomicU32::new(0));
    let mut slots = [const { AtomicU64::new(0) }; 97];
    let FrameEnds {
        mut producer,
        consumer,
    } = FrameEnds::start(&mut h, &mut t, &mut slots, u32::MAX - 42).unwrap();
    let mut stream = SoloPlaybackStream::with_consumer(
        SoloPlaybackClock::new(192_000, 200).unwrap(),
        consumer,
        UrbPacking::Four,
    );
    assert!(producer.try_write(&[[1; 8]; 95]));
    let mut buffer = [[0xfe; 8]; 97];
    let unexpected =
        |_: &[u32], _: &mut [[u8; 8]]| -> Result<(), ()> { panic!("premature submit") };
    assert_eq!(
        stream.submit_queued(&mut buffer[..95], unexpected),
        Err(PlaybackSubmitError::ShortTransfer)
    );
    assert_eq!(
        stream.submit_queued(&mut buffer, unexpected),
        Err(PlaybackSubmitError::InvalidGrant)
    );
    assert_eq!(buffer, [[0xfe; 8]; 97]);
    assert!(producer.try_write(&[[2; 8]]));
    assert_eq!(
        stream.submit_queued(&mut buffer, |lengths, data| {
            assert_eq!(lengths, &[192; 4]);
            assert_eq!(data.len(), 96);
            assert_eq!(data[95], [2; 8]);
            assert!(
                producer.try_write(&[[3; 8]]),
                "concurrent append into the last free slot"
            );
            data[0] = [99; 8]; // The refused reservation can be dirty; retry restages it.
            Err("refused")
        }),
        Err(PlaybackSubmitError::Backend("refused"))
    );
    assert!(!producer.try_write(&[[4; 8]]));
    stream
        .submit_queued(&mut buffer, |lengths, data| {
            assert_eq!(lengths, &[192; 4]);
            assert_eq!(&data[..95], &[[1; 8]; 95]);
            assert_eq!(data[95], [2; 8]);
            Ok::<(), ()>(())
        })
        .unwrap();
    assert_eq!(buffer[96], [0xfe; 8]);
    assert!(producer.try_write(&[[4; 8]; 95]));
    stream
        .submit_queued(&mut buffer, |_, data| {
            assert_eq!(data[0], [3; 8], "preserve the append made during refusal");
            assert_eq!(&data[1..], &[[4; 8]; 95]);
            Ok::<(), ()>(())
        })
        .unwrap();
}

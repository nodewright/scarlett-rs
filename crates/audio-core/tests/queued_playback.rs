use audio_core::{
    SoloPlaybackClock,
    packing::UrbPacking,
    playback_submission::{PlaybackSubmitError, SoloPlaybackStream},
    spsc::FrameEnds,
};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

#[test]
fn backend_acceptance_alone_retires_the_wrapped_playback_prefix() {
    let (mut head, mut tail) = (AtomicU32::new(0), AtomicU32::new(0));
    let mut slots = [const { AtomicU64::new(0) }; 11];
    let FrameEnds {
        mut producer,
        mut consumer,
    } = FrameEnds::start(&mut head, &mut tail, &mut slots, u32::MAX - 12).unwrap();
    assert!(producer.try_write(&[[0; 8]; 9]));
    assert!(consumer.try_read(&mut [[0; 8]; 9]));
    let input: [[u8; 8]; 11] = core::array::from_fn(|i| [u8::try_from(i + 1).unwrap(); 8]);
    assert!(producer.try_write(&input));
    let mut stream = SoloPlaybackStream::with_consumer(
        SoloPlaybackClock::new(44_100, 48).unwrap(),
        consumer,
        UrbPacking::One,
    );
    let mut refused = [[0xfe; 8]; 7];
    let result = stream.submit_queued(&mut refused, |lengths, data| {
        assert_eq!(lengths, &[40]);
        assert_eq!(data, &input[..5]);
        assert!(
            !producer.try_write(&[[99; 8]]),
            "slots must stay live inside accept"
        );
        Err("busy")
    });
    assert_eq!(
        result,
        Err(PlaybackSubmitError::Backend("busy")),
        "return the refusal from the staged shared FIFO"
    );
    assert_eq!(&refused[5..], &[[0xfe; 8]; 2]);
    assert!(!producer.try_write(&[[99; 8]]));

    let mut accepted_buffers = Vec::new();
    let mut first = [[0; 8]; 5];
    let mut second = [[0; 8]; 6];
    stream
        .submit_queued(&mut first, |lengths, data| {
            assert_eq!(lengths, &[40], "retry uses unchanged clock credit");
            assert_eq!(data, &input[..5]);
            assert!(!producer.try_write(&[[99; 8]]));
            accepted_buffers.push(data);
            Ok::<(), ()>(())
        })
        .unwrap();
    assert!(!producer.try_write(&[[99; 8]; 6]));
    assert!(producer.try_write(&[[99; 8]; 5]));
    stream
        .submit_queued(&mut second, |lengths, data| {
            assert_eq!(lengths, &[48]);
            assert!(!producer.try_write(&[[99; 8]]));
            accepted_buffers.push(data);
            Ok::<(), ()>(())
        })
        .unwrap();
    assert!(producer.try_write(&[[100; 8]; 6]));
    assert_eq!(accepted_buffers.pop().unwrap(), &input[5..]);
    assert_eq!(accepted_buffers.pop().unwrap(), &input[..5]);
    assert_eq!(head.load(Ordering::Relaxed), 7);
}

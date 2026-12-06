use audio_core::{
    SoloPlaybackClock,
    packing::UrbPacking,
    playback_submission::{PlaybackSubmitError, SoloPlaybackStream},
    ring::ConsumerCursor,
};

#[test]
fn preview_tracks_only_accepted_packed_frames() {
    let fifo = [[0; 8]; 128];
    let mut transfer = [[0; 8]; 96];
    for rate in [44_100, 48_000, 88_200, 96_000, 176_400, 192_000] {
        for packing in [UrbPacking::One, UrbPacking::Two, UrbPacking::Four] {
            let mut stream = SoloPlaybackStream::new(
                SoloPlaybackClock::new(rate, 200).unwrap(),
                ConsumerCursor {
                    sequence: 0,
                    slot: 0,
                },
                packing,
            );
            let packets = u32::from(packing.microframes());
            // 80 microframes span a whole phase cycle for every supported rate.
            for group in 0..80 {
                let head = group * packets * rate / 8_000;
                let tail = (group + 1) * packets * rate / 8_000;
                let frames = usize::try_from(tail - head).unwrap();
                assert_eq!(
                    stream.next_transfer_frames(),
                    frames,
                    "preview the exact packed frame count, including carried credit"
                );
                let unexpected = |_: &[u32], _: &mut [[u8; 8]]| -> Result<(), ()> {
                    panic!("short grant called the backend")
                };
                assert_eq!(
                    stream.submit(tail, &fifo, &mut transfer[..frames - 1], unexpected),
                    Err(PlaybackSubmitError::ShortTransfer)
                );
                assert_eq!(
                    stream.submit(tail - 1, &fifo, &mut transfer, unexpected),
                    Err(PlaybackSubmitError::InvalidGrant)
                );
                assert_eq!(
                    stream.submit(tail, &fifo, &mut transfer, |_, _| Err(())),
                    Err(PlaybackSubmitError::Backend(()))
                );
                assert_eq!(stream.next_transfer_frames(), frames);
                let next = stream
                    .submit(tail, &fifo, &mut transfer[..frames], |lengths, data| {
                        assert_eq!(lengths.len(), usize::from(packing.microframes()));
                        assert_eq!(data.len(), frames);
                        Ok::<(), ()>(())
                    })
                    .unwrap();
                assert_eq!(next.sequence, tail);
            }
        }
    }
}

#[test]
fn accepted_urbs_alone_consume_the_fractional_fifo_prefix() {
    // Two frame sequences wrap independently: a 13-slot FIFO and a u32 counter.
    let head = ConsumerCursor {
        sequence: u32::MAX - 3,
        slot: 9,
    };
    let mut stream = SoloPlaybackStream::new(
        SoloPlaybackClock::new(44_100, 48).unwrap(),
        head,
        UrbPacking::One,
    );
    let fifo: [[u8; 8]; 13] = core::array::from_fn(|i| [u8::try_from(i).unwrap(); 8]);
    let tail = head.sequence.wrapping_add(13);
    let mut transfer = [[0xfe; 8]; 8];
    let mut attempts = 0;
    for accepted in [false, true] {
        let result = stream.submit(tail, &fifo, &mut transfer, |lengths, data| {
            attempts += 1;
            assert_eq!(lengths, &[40]);
            assert_eq!(data, &[[9; 8], [10; 8], [11; 8], [12; 8], [0; 8]]);
            if accepted { Ok(()) } else { Err("busy") }
        });
        if accepted {
            assert_eq!(
                result,
                Ok(ConsumerCursor {
                    sequence: 1,
                    slot: 1
                })
            );
        } else {
            assert_eq!(
                result,
                Err(PlaybackSubmitError::Backend("busy")),
                "return the refusal without consuming the staged prefix"
            );
        }
    }
    assert_eq!(attempts, 2);
    assert_eq!(&transfer[5..], &[[0xfe; 8]; 3]);
    let next = stream.submit(tail, &fifo, &mut transfer, |lengths, data| {
        assert_eq!(lengths, &[48], "carry accepted fractional credit");
        assert_eq!(data, &fifo[1..7]);
        Ok::<(), ()>(())
    });
    assert_eq!(
        next,
        Ok(ConsumerCursor {
            sequence: 7,
            slot: 7
        })
    );
}

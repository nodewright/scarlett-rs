use audio_core::{
    SoloPlaybackClock,
    packing::UrbPacking,
    playback_submission::{PlaybackSubmitError, SoloPlaybackStream},
    ring::ConsumerCursor,
};

#[test]
fn preparation_is_all_or_nothing_across_four_intervals() {
    let mut stream = SoloPlaybackStream::new(
        SoloPlaybackClock::new(192_000, 192).unwrap(),
        ConsumerCursor {
            sequence: 10,
            slot: 7,
        },
        UrbPacking::Four,
    );
    let fifo = [[1; 8]; 99];
    let mut reservation = [[0xaa; 8]; 97];
    for (tail, size, error) in [
        (106, 95, PlaybackSubmitError::ShortTransfer),
        (105, 97, PlaybackSubmitError::InvalidGrant),
        (110, 97, PlaybackSubmitError::InvalidGrant),
    ] {
        let result = stream.submit(tail, &fifo, &mut reservation[..size], |_, _| {
            panic!("must not submit a partial URB")
        });
        assert_eq!(result, Err::<_, PlaybackSubmitError<()>>(error));
        assert_eq!(reservation, [[0xaa; 8]; 97]);
    }
    let result = stream.submit(106, &fifo, &mut reservation, |lengths, data| {
        assert_eq!(lengths, &[192; 4]);
        assert_eq!(data, &[[1; 8]; 96]);
        Ok::<(), ()>(())
    });
    assert_eq!(
        result,
        Ok(ConsumerCursor {
            sequence: 106,
            slot: 4
        })
    );
    assert_eq!(reservation[96], [0xaa; 8]);
}

#[test]
fn two_accepted_buffers_remain_independent_of_completion_order() {
    let mut stream = SoloPlaybackStream::new(
        SoloPlaybackClock::new(44_100, 48).unwrap(),
        ConsumerCursor {
            sequence: 0,
            slot: 0,
        },
        UrbPacking::Two,
    );
    let fifo: [[u8; 8]; 22] = core::array::from_fn(|i| [u8::try_from(i).unwrap(); 8]);
    let mut buffers = [[[0; 8]; 12]; 2];
    let mut in_flight = Vec::new();
    for (i, buffer) in buffers.iter_mut().enumerate() {
        let next = stream
            .submit(22, &fifo, buffer, |lengths, data| {
                assert_eq!(lengths, &[40, 48]);
                in_flight.push(data);
                Ok::<(), ()>(())
            })
            .unwrap();
        assert_eq!(next.sequence as usize, 11 * (i + 1));
    }
    // The backend retained the two transfer borrows, not the FIFO or the
    // stream. Releasing the second buffer first cannot consume more frames.
    assert_eq!(in_flight.pop().unwrap(), &fifo[11..]);
    assert_eq!(in_flight.pop().unwrap(), &fifo[..11]);
    let mut retry = [[0; 8]; 12];
    let result = stream.submit(22, &fifo, &mut retry, |_, _| panic!("FIFO is empty"));
    assert_eq!(
        result,
        Err::<_, PlaybackSubmitError<()>>(PlaybackSubmitError::InvalidGrant)
    );
}

use audio_core::playback::fill_solo_playback_packet;

#[test]
fn copy_exactly_one_playback_packet_from_the_fifo_grant() {
    // The logical FIFO begins at byte 61 of this backing array and wraps.
    let ring = core::array::from_fn::<_, 80, _>(|i| u8::try_from(i).unwrap());
    let grant = (&ring[61..], &ring[..39]);
    let mut transfer = [0xff; 70];
    assert_eq!(
        fill_solo_playback_packet(44_100, 6, 48, grant, &mut transfer, 7..65),
        Some(48),
        "fill the reserved playback slot from the wrapped FIFO grant"
    );
    assert_eq!(&transfer[..7], &[0xff; 7]);
    assert_eq!(&transfer[7..26], &ring[61..]);
    assert_eq!(&transfer[26..55], &ring[..29]);
    assert_eq!(&transfer[55..], &[0xff; 15]);
}

#[test]
fn accept_exact_fits_in_one_or_two_spans() {
    let payload = core::array::from_fn::<_, 200, _>(|i| u8::try_from(i).unwrap());
    for split in [0, 1, 120, 199, 200] {
        let mut transfer = [0xff; 205];
        assert_eq!(
            fill_solo_playback_packet(
                192_000,
                25,
                200,
                payload.split_at(split),
                &mut transfer,
                5..205
            ),
            Some(200)
        );
        assert_eq!(&transfer[..5], &[0xff; 5]);
        assert_eq!(&transfer[5..], payload);
    }
}

#[test]
fn rejection_preserves_the_entire_transfer_including_the_slot() {
    let fifo = [0x11; 48];
    let original = [0xa5; 54];
    let reversed = 5;
    for (rate, frames, limit, readable, slot) in [
        (44_100, 6, 48, 47, 5..53), // short FIFO grant
        (44_100, 6, 48, 48, 5..52), // short reservation
        (44_100, 6, 48, 48, 5..55), // payload fits but reservation is invalid
        (44_100, 6, 48, 48, reversed..4),
        (44_100, 6, 48, 48, usize::MAX..usize::MAX),
        (44_100, 6, 47, 48, 5..53), // short endpoint
        (44_100, 4, 48, 48, 5..53), // outside nominal window
        (64_000, 6, 48, 48, 5..53), // unsupported rate
        (48_000, u32::MAX, 48, 48, 5..53),
    ] {
        let mut transfer = original;
        assert_eq!(
            fill_solo_playback_packet(
                rate,
                frames,
                limit,
                fifo[..readable].split_at(23),
                &mut transfer,
                slot
            ),
            None
        );
        assert_eq!(transfer, original);
    }
}

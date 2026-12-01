use audio_core::capture::{CapturePacket, CaptureResult, copy_capture_packets};

fn packet(offset: usize, requested_length: u32, actual_length: u32) -> CapturePacket {
    CapturePacket {
        offset,
        requested_length,
        actual_length,
        status: 0,
    }
}

#[test]
fn drop_a_bad_slot_without_losing_its_neighbors() {
    let transfer: Vec<u8> = (0..64).collect();
    let packets = [
        packet(0, 16, 8),  // short, valid
        packet(16, 8, 16), // would read the next slot
        CapturePacket {
            status: -18,
            ..packet(24, 8, 8)
        },
        packet(32, 8, 7),   // partial stereo frame
        packet(40, 16, 16), // crosses the grant's wrap
        packet(56, 8, 8),   // no room left
        packet(64, 0, 0),   // valid empty completion
    ];
    let mut first = [0xee; 18];
    let mut second = [0xee; 10];
    let result = copy_capture_packets(
        &packets,
        &transfer,
        8,
        200,
        (&mut first[1..17], &mut second[1..9]),
    );
    assert_eq!(
        result,
        CaptureResult {
            copied_bytes: 24,
            dropped_packets: 4
        },
        "count only rejected packets and deliver both valid neighbors"
    );
    assert_eq!(&first[1..9], &transfer[..8]);
    assert_eq!(&first[9..17], &transfer[40..48]);
    assert_eq!(&second[1..9], &transfer[48..56]);
    assert_eq!(
        (first[0], first[17], second[0], second[9]),
        (0xee, 0xee, 0xee, 0xee)
    );
}

#[test]
fn continue_at_the_unused_grant_after_a_wrapped_200_byte_packet() {
    let transfer = core::array::from_fn::<_, 224, _>(|i| u8::try_from(i).unwrap());
    let packets = [packet(8, 200, 200), packet(216, 8, 8)];
    let mut ring = [0xee; 224];
    let (low, high) = ring.split_at_mut(82);
    let result = copy_capture_packets(
        &packets,
        &transfer,
        8,
        200,
        (&mut high[..137], &mut low[..78]),
    );
    assert_eq!(
        result,
        CaptureResult {
            copied_bytes: 208,
            dropped_packets: 0
        }
    );
    assert_eq!(&ring[82..219], &transfer[8..145]);
    assert_eq!(&ring[..63], &transfer[145..208]);
    assert_eq!(&ring[63..71], &transfer[216..224]);
    assert_eq!(&ring[71..82], &[0xee; 11]);
    assert_eq!(&ring[219..], &[0xee; 5]);
}

#[test]
fn an_oversized_packet_takes_no_space_from_a_later_short_one() {
    let data: Vec<u8> = (0..32).collect();
    for split in 0..=15 {
        let mut first = vec![0xff; split];
        let mut second = vec![0xff; 15 - split];
        let packets = [packet(0, 16, 16), packet(16, 16, 8)];
        let result = copy_capture_packets(&packets, &data, 8, 16, (&mut first, &mut second));
        assert_eq!(
            result,
            CaptureResult {
                copied_bytes: 8,
                dropped_packets: 1
            },
            "a refused packet must leave the entire remaining grant available"
        );
        first.extend(second);
        assert_eq!(&first[..8], &data[16..24]);
        assert_eq!(&first[8..], &[0xff; 7]);
    }
}

#[test]
fn check_status_and_the_submitted_reservation_even_for_empty_completions() {
    let data = [9; 8];
    let mut out = [0xaa; 8];
    let packets = [
        CapturePacket {
            status: -1,
            ..packet(0, 0, 0)
        },
        packet(9, 0, 0),
        packet(usize::MAX, 1, 0),
        packet(4, 8, 0), // reservation ends beyond the actual allocation
        packet(0, 9, 0),
        packet(8, 0, 0),
    ];
    let result = copy_capture_packets(&packets, &data, 8, 8, (&mut out, &mut []));
    assert_eq!(
        result,
        CaptureResult {
            copied_bytes: 0,
            dropped_packets: 5
        }
    );
    assert_eq!(out, [0xaa; 8]);
    let beyond_endpoint =
        copy_capture_packets(&[packet(0, 8, 4)], &data, 4, 7, (&mut out, &mut []));
    assert_eq!(
        beyond_endpoint,
        CaptureResult {
            copied_bytes: 0,
            dropped_packets: 1
        }
    );
    assert_eq!(out, [0xaa; 8]);
    assert_eq!(
        copy_capture_packets(&[packet(8, 0, 0)], &data, 0, 8, (&mut [], &mut [])).dropped_packets,
        1
    );
    assert_eq!(
        copy_capture_packets(&[], &data, 8, 8, (&mut [], &mut [])),
        CaptureResult::default()
    );
}

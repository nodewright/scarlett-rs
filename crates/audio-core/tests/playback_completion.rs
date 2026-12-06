use audio_core::{
    SoloPlaybackClock,
    packing::UrbPacking,
    pcm_position::PcmPosition,
    playback_completion::{
        PlaybackCompletion, PlaybackPacketCompletion, completed_playback_frames,
    },
    playback_submission::SoloPlaybackStream,
    ring::ConsumerCursor,
};

#[test]
fn matching_total_does_not_confirm_individual_playback_packets() {
    let mut stream = SoloPlaybackStream::new(
        SoloPlaybackClock::new(44_100, 200).unwrap(),
        ConsumerCursor {
            sequence: 0,
            slot: 0,
        },
        UrbPacking::Four,
    );
    let mut accepted = [0; 4];
    let mut bytes = 0;
    stream
        .submit(32, &[[0; 8]; 32], &mut [[0; 8]; 32], |lengths, data| {
            accepted.copy_from_slice(lengths);
            bytes = u32::try_from(data.len() * 8).unwrap();
            Ok::<(), ()>(())
        })
        .unwrap();
    assert_eq!(accepted, [40, 48, 40, 48]);
    let mut offset = 0;
    let mut packets = accepted.map(|actual_length| {
        let packet = PlaybackPacketCompletion {
            offset,
            actual_length,
            status: 0,
        };
        offset += actual_length;
        packet
    });
    let count = |packets: &[PlaybackPacketCompletion]| {
        completed_playback_frames(
            &accepted,
            bytes,
            200,
            PlaybackCompletion {
                status: 0,
                error_count: 0,
                actual_length: bytes,
                packets,
            },
        )
    };
    let mut position = PcmPosition::new(64, 16).unwrap();
    packets[0].actual_length = 48;
    packets[1].actual_length = 40;
    assert_eq!(
        count(&packets).map(|frames| position.complete(frames)),
        None,
        "an aggregate byte match does not confirm the accepted packet lengths"
    );
    assert_eq!(position.position(), 0);
    packets[0].actual_length = 40;
    packets[1].actual_length = 48;
    assert_eq!(count(&packets), Some(22));
    assert!(position.complete(count(&packets).unwrap()));
    assert_eq!(position.position(), 22);
}

#[test]
fn reject_inconsistent_status_count_offset_or_extent() {
    let packet = PlaybackPacketCompletion {
        offset: 0,
        actual_length: 48,
        status: 0,
    };
    let good = PlaybackCompletion {
        status: 0,
        error_count: 0,
        actual_length: 48,
        packets: &[packet],
    };
    let count = |lengths: &[u32], bytes, max, completion| {
        completed_playback_frames(lengths, bytes, max, completion)
    };
    assert_eq!(count(&[48], 48, 48, good), Some(6));
    assert_eq!(count(&[48], 48, 47, good), None);
    assert_eq!(
        count(
            &[0],
            0,
            48,
            PlaybackCompletion {
                actual_length: 0,
                ..good
            }
        ),
        None
    );
    assert_eq!(count(&[47], 48, 48, good), None);
    assert_eq!(count(&[], 48, 48, good), None);
    assert_eq!(count(&[48, 48, 48], 48, 48, good), None);
    assert_eq!(count(&[48, 48], 48, 48, good), None);
    assert_eq!(
        count(&[48], 48, 48, PlaybackCompletion { status: -2, ..good }),
        None
    );
    assert_eq!(
        count(
            &[48],
            48,
            48,
            PlaybackCompletion {
                error_count: 1,
                ..good
            }
        ),
        None
    );
    assert_eq!(
        count(
            &[48],
            48,
            48,
            PlaybackCompletion {
                actual_length: 40,
                ..good
            }
        ),
        None
    );
    assert_eq!(
        count(
            &[48],
            56,
            48,
            PlaybackCompletion {
                actual_length: 56,
                ..good
            }
        ),
        None
    );
    for bad in [
        PlaybackPacketCompletion {
            status: -2,
            ..packet
        },
        PlaybackPacketCompletion {
            offset: 8,
            ..packet
        },
        PlaybackPacketCompletion {
            actual_length: 40,
            ..packet
        },
    ] {
        assert_eq!(
            completed_playback_frames(
                &[48],
                48,
                48,
                PlaybackCompletion {
                    packets: &[bad],
                    ..good
                }
            ),
            None
        );
    }
}

fn compact_packets<const N: usize>(lengths: [u32; N]) -> [PlaybackPacketCompletion; N] {
    let mut offset = 0;
    lengths.map(|actual_length| {
        let packet = PlaybackPacketCompletion {
            offset,
            actual_length,
            status: 0,
        };
        offset += actual_length;
        packet
    })
}

#[test]
fn equal_counts_and_matching_extents_still_require_supported_packing_and_whole_frames() {
    fn count<const N: usize>(lengths: [u32; N]) -> Option<u32> {
        let bytes = lengths.iter().sum();
        completed_playback_frames(
            &lengths,
            bytes,
            u16::MAX,
            PlaybackCompletion {
                status: 0,
                error_count: 0,
                actual_length: bytes,
                packets: &compact_packets(lengths),
            },
        )
    }

    assert_eq!(count([]), None);
    assert_eq!(count([48; 3]), None);
    assert_eq!(count([48; 5]), None);
    // Two misaligned packets, but a group extent divisible by eight.
    assert_eq!(count([47, 49]), None);
    assert_eq!(count([32_768; 2]), Some(8_192));
}

#[test]
fn retire_a_fractional_group_against_its_own_accepted_lengths() {
    let mut stream = SoloPlaybackStream::new(
        SoloPlaybackClock::new(44_100, 200).unwrap(),
        ConsumerCursor {
            sequence: 0,
            slot: 0,
        },
        UrbPacking::Four,
    );
    let fifo = [[0; 8]; 256];
    let mut transfers = [[[0; 8]; 24]; 11];
    let mut receipts = [([0; 4], 0); 11];
    for (receipt, transfer) in receipts.iter_mut().zip(&mut transfers) {
        stream
            .submit(256, &fifo, transfer, |lengths, data| {
                receipt.0.copy_from_slice(lengths);
                receipt.1 = u32::try_from(data.len() * 8).unwrap();
                Ok::<(), ()>(())
            })
            .unwrap();
    }
    let (tenth, tenth_bytes) = receipts[9];
    let (eleventh, eleventh_bytes) = receipts[10];
    assert_eq!((tenth, tenth_bytes), ([40, 48, 40, 48], 176));
    assert_eq!((eleventh, eleventh_bytes), ([48, 40, 48, 40], 176));
    let returned = PlaybackCompletion {
        status: 0,
        error_count: 0,
        actual_length: tenth_bytes,
        packets: &compact_packets(tenth),
    };
    assert_eq!(
        completed_playback_frames(&eleventh, eleventh_bytes, 200, returned),
        None
    );
    assert_eq!(
        completed_playback_frames(&tenth, tenth_bytes, 200, returned),
        Some(22)
    );
}

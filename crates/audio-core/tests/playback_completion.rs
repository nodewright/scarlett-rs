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

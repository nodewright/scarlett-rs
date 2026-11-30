use audio_core::{SoloEndpoint, SoloStreamClock, solo_configuration_clock};

const SOLO: &[u8] = include_bytes!("fixtures/solo-0645-config.bin");
const PLAY: SoloEndpoint = SoloEndpoint::Playback;
const CAP: SoloEndpoint = SoloEndpoint::Capture;

fn with_insert(offset: usize, extra: &[u8]) -> Vec<u8> {
    let mut copy = SOLO.to_vec();
    copy.splice(offset..offset, extra.iter().copied());
    let length = u16::try_from(copy.len()).unwrap().to_le_bytes();
    copy[2..4].copy_from_slice(&length);
    copy
}

#[test]
fn each_stream_resolves_its_own_terminal_and_source_controls() {
    let expected = SoloStreamClock {
        control_interface: 0,
        source_id: 0x29,
        source_controls: 7,
    };
    for direction in [PLAY, CAP] {
        assert_eq!(
            solo_configuration_clock(SOLO, direction),
            Some(expected),
            "resolve the active stream in its own audio function"
        );
    }
    // Give capture its own selector/source in the same AC block.
    let mut two = with_insert(
        145,
        &[
            8, 0x24, 10, 0x31, 3, 1, 0, 0, 8, 0x24, 11, 0x32, 1, 0x31, 0, 0,
        ],
    );
    two[32] += 16; // AC wTotalLength
    two[133 + 8] = 0x32; // output terminal bCSourceID
    assert_eq!(solo_configuration_clock(&two, PLAY), Some(expected));
    assert_eq!(
        solo_configuration_clock(&two, CAP),
        Some(SoloStreamClock {
            source_id: 0x31,
            source_controls: 1,
            ..expected
        })
    );
    two[16 + 218 + 3] = 2; // capture AS_GENERAL refers to playback's terminal
    assert_eq!(solo_configuration_clock(&two, CAP), None);
}

#[test]
fn neither_control_entities_nor_streams_can_be_borrowed_from_a_neighbor() {
    for (offset, value) in [
        (10, 0xff),
        (11, 1),
        (12, 2),
        (13, 2),
        (14, 1),
        (15, 0),
        (19, 3),
        (20, 1),
        (22, 0xff),
        (23, 2),
        (24, 0),
        (32, 118),
        (32, 120),
    ] {
        let mut bad = SOLO.to_vec();
        bad[offset] = value;
        assert_eq!(
            solo_configuration_clock(&bad, PLAY),
            None,
            "offset {offset}"
        );
    }
    let foreign = [8, 11, 3, 1, 0xff, 1, 0, 0];
    // No descriptor after the next IAD may supply the missing capture interface,
    // even if the rest of the configuration still matches the Solo formats.
    for offset in [17, 145, 200] {
        assert_eq!(
            solo_configuration_clock(&with_insert(offset, &foreign), CAP),
            None
        );
    }
    for extra in [
        &SOLO[9..17],
        &SOLO[17..26],
        &[8, 11, 2, 2, 1, 0, 0x20, 0],
        &[8, 11, 255, 2, 1, 0, 0x20, 0],
        &[8, 11, 3, 0, 1, 0, 0x20, 0],
        &[2, 11],
    ] {
        assert_eq!(
            solo_configuration_clock(&with_insert(255, extra), PLAY),
            None
        );
    }
    assert!(solo_configuration_clock(&with_insert(255, &foreign), CAP).is_some());
}

#[test]
fn require_complete_endpoint_formats_and_framing_before_returning_a_clock() {
    for length in 0..SOLO.len() {
        assert_eq!(solo_configuration_clock(&SOLO[..length], PLAY), None);
    }
    for offset in [168, 184, 187, 223, 238, 242] {
        let mut bad = SOLO.to_vec();
        bad[offset] ^= 1;
        assert_eq!(
            solo_configuration_clock(&bad, PLAY),
            None,
            "offset {offset}"
        );
    }
    let mut bad_tail = SOLO.to_vec();
    bad_tail[264] = 8;
    assert_eq!(solo_configuration_clock(&bad_tail, CAP), None);
}

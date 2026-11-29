use audio_core::{SoloEndpoint, packet_range, parse_solo_endpoint};

// Standard endpoint fields reconstructed from the stock alt-1 descriptor report.
const PLAYBACK: [u8; 7] = [7, 5, 0x01, 0x0d, 200, 0, 1];
const CAPTURE: [u8; 7] = [7, 5, 0x81, 0x0d, 200, 0, 1];

#[test]
fn recognizes_both_directions_and_leaves_trailing_descriptors_alone() {
    assert_eq!(parse_solo_endpoint(&PLAYBACK), Some(SoloEndpoint::Playback));
    assert_eq!(
        parse_solo_endpoint(&[&CAPTURE[..], &[8, 0x25, 1]].concat()),
        Some(SoloEndpoint::Capture)
    );
}

#[test]
fn rejects_truncation_and_mismatched_fields() {
    for length in 0..PLAYBACK.len() {
        assert_eq!(parse_solo_endpoint(&PLAYBACK[..length]), None);
    }
    for index in 0..PLAYBACK.len() {
        let mut bad = PLAYBACK;
        bad[index] ^= 1;
        assert_eq!(parse_solo_endpoint(&bad), None);
    }
}

#[test]
fn accepts_exact_endpoint_and_dma_boundaries() {
    assert_eq!(packet_range(32, 200, 8, 200, 232), Some(32..232));
    assert_eq!(packet_range(232, 0, 8, 200, 232), Some(232..232));
}

#[test]
fn rejects_bad_geometry_without_wrapping() {
    assert_eq!(packet_range(0, 0, 0, 200, 200), None);
    assert_eq!(packet_range(0, 201, 1, 200, 256), None);
    assert_eq!(packet_range(0, 199, 8, 200, 200), None);
    assert_eq!(packet_range(33, 200, 8, 200, 232), None);
    assert_eq!(packet_range(233, 0, 8, 200, 232), None);
    assert_eq!(packet_range(usize::MAX - 7, 8, 8, 200, usize::MAX), None);
    assert_eq!(packet_range(0, u32::MAX, 1, 200, usize::MAX), None);
}

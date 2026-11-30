use audio_core::solo_playback_packet_bytes;

const SOLO_ENDPOINT_BYTES: u16 = 200;
// Inclusive whole-frame counts within one frame of rate / 8000.
const CASES: [(u32, u32, u32); 6] = [
    (44_100, 5, 6),
    (48_000, 5, 7),
    (88_200, 11, 12),
    (96_000, 11, 13),
    (176_400, 22, 23),
    (192_000, 23, 25),
];

#[test]
fn playback_packet_must_fit_the_nominal_window_and_endpoint() {
    for (rate, low, high) in CASES {
        for frames in low..=high {
            let bytes = frames * 8;
            assert_eq!(
                solo_playback_packet_bytes(rate, frames, SOLO_ENDPOINT_BYTES),
                Some(bytes),
                "admit the complete stereo packet inside the Solo rate window"
            );
            let exact = u16::try_from(bytes).unwrap();
            assert_eq!(solo_playback_packet_bytes(rate, frames, exact), Some(bytes));
            assert_eq!(solo_playback_packet_bytes(rate, frames, exact - 1), None);
        }
        for frames in [0, low - 1, high + 1, 0x2000_0006, u32::MAX] {
            assert_eq!(solo_playback_packet_bytes(rate, frames, u16::MAX), None);
        }
        assert_eq!(
            solo_playback_packet_bytes(rate + 1, low, SOLO_ENDPOINT_BYTES),
            None
        );
    }
    for rate in [0, 8_000, u32::MAX] {
        assert_eq!(solo_playback_packet_bytes(rate, 1, u16::MAX), None);
    }
}

#[test]
fn synthetic_ideal_packets_fit_individually_at_all_six_rates() {
    // Sample one full 80-microframe period of the fractional 44.1 kHz case.
    // This is a reference input sequence, not a playback scheduler.
    for (rate, _, _) in CASES {
        let cumulative = |n: u32| n * rate / 8_000;
        for n in 0..80 {
            let frames = cumulative(n + 1) - cumulative(n);
            assert_eq!(
                solo_playback_packet_bytes(rate, frames, SOLO_ENDPOINT_BYTES),
                Some(frames * 8)
            );
        }
    }
}

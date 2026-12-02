use audio_core::{SoloPlaybackClock, solo_playback_packet_bytes};

const RATES: [u32; 6] = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000];

#[test]
fn committed_packets_carry_the_fraction_across_urb_boundaries() {
    for rate in RATES {
        let endpoint_max = u16::try_from(rate.div_ceil(8_000) * 8).unwrap();
        let mut clock = SoloPlaybackClock::new(rate, endpoint_max).unwrap();
        let mut packets = 0;
        let mut sent = 0;
        for grouping in [1, 2, 4].into_iter().cycle().take(240) {
            for _ in 0..grouping {
                let (frames, next) = clock.plan_packet();
                assert_eq!(clock.plan_packet(), (frames, next), "uncommitted retry");
                assert_eq!(
                    solo_playback_packet_bytes(rate, frames, endpoint_max),
                    Some(frames * 8)
                );
                packets += 1;
                sent += frames;
                assert_eq!(
                    sent,
                    packets * rate / 8_000,
                    "carry the fractional frame into the next interval"
                );
                clock = next;
            }
        }
    }
}

#[test]
fn setup_requires_a_supported_rate_and_room_for_its_largest_packet() {
    for rate in RATES {
        let limit = u16::try_from(rate.div_ceil(8_000) * 8).unwrap();
        assert!(SoloPlaybackClock::new(rate, limit).is_some());
        assert_eq!(SoloPlaybackClock::new(rate, limit - 1), None);
        assert_eq!(SoloPlaybackClock::new(rate, 0), None);
    }
    for rate in [0, 44_099, 64_000, 192_001, u32::MAX] {
        assert_eq!(SoloPlaybackClock::new(rate, u16::MAX), None);
    }
}

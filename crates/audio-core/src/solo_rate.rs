#[cfg(creusot)]
use creusot_std::prelude::ensures;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[path = "synchronous_playback.rs"]
mod synchronous_playback;
pub use synchronous_playback::SoloPlaybackClock;

#[cfg_attr(creusot, ensures(result == (hz@ == 44100 || hz@ == 48000 || hz@ == 88200 ||
    hz@ == 96000 || hz@ == 176400 || hz@ == 192000)))]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result == (hz == 44100 || hz == 48000 || hz == 88200 ||
        hz == 96000 || hz == 176400 || hz == 192000),
))]
pub(crate) fn solo_rate_supported(hz: u32) -> bool {
    matches!(hz, 44_100 | 48_000 | 88_200 | 96_000 | 176_400 | 192_000)
}

/// Return nominal frames per high-speed microframe in Q16.16, rounded to the
/// nearest representable value. The caller supplies a confirmed Solo rate;
/// this conversion neither confirms hardware state nor measures clock drift.
#[cfg_attr(creusot, ensures((result != None) == (rate_hz@ == 44100 || rate_hz@ == 48000 ||
    rate_hz@ == 88200 || rate_hz@ == 96000 || rate_hz@ == 176400 || rate_hz@ == 192000)))]
#[cfg_attr(creusot, ensures(match result {
    Some(bits) => rate_hz@ * 65536 - 4000 < bits@ * 8000 && bits@ * 8000 < rate_hz@ * 65536 + 4000,
    None => true,
}))]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures ({
        let rate = rate_hz as int;
        &&& result.is_some() == (rate == 44100 || rate == 48000 || rate == 88200 ||
            rate == 96000 || rate == 176400 || rate == 192000)
        &&& match result {
            Some(bits) => rate * 65536 - 4000 < bits as int * 8000 && bits as int * 8000 < rate * 65536 + 4000,
            None => true,
        }
    }),
))]
#[must_use]
pub fn solo_nominal_q16_16(rate_hz: u32) -> Option<u32> {
    if !solo_rate_supported(rate_hz) {
        return None;
    }
    // 65,536 Q16.16 units per frame / 8,000 microframes/s = 1,024/125.
    // The denominator is odd, so there is no half-unit tie.
    Some((rate_hz * 1_024 + 62) / 125)
}

/// Return the byte length of a proposed playback packet for one 125 µs Solo
/// service interval. Admit only whole stereo frames within ±1 frame of the
/// exact nominal rate per interval and within the validated endpoint's byte
/// limit. This checks one packet; it does not select a frame count or cadence.
#[cfg_attr(creusot, ensures((result != None) == (
    (rate_hz@ == 44100 || rate_hz@ == 48000 || rate_hz@ == 88200 ||
     rate_hz@ == 96000 || rate_hz@ == 176400 || rate_hz@ == 192000) &&
    rate_hz@ - 8000 <= 8000 * frames@ && 8000 * frames@ <= rate_hz@ + 8000 &&
    frames@ * 8 <= endpoint_max@
)))]
#[cfg_attr(creusot, ensures(match result {
    Some(bytes) => bytes@ == frames@ * 8 && bytes@ <= 200,
    None => true,
}))]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures ({
        let rate = rate_hz as int;
        let scaled = frames as int * 8000;
        let supported = rate == 44100 || rate == 48000 || rate == 88200 ||
            rate == 96000 || rate == 176400 || rate == 192000;
        &&& result.is_some() == (supported && rate - 8000 <= scaled <= rate + 8000 &&
            frames as int * 8 <= endpoint_max as int)
        &&& match result {
            Some(bytes) => bytes as int == frames as int * 8 && bytes <= 200,
            None => true,
        }
    }),
))]
#[must_use]
pub fn solo_playback_packet_bytes(rate_hz: u32, frames: u32, endpoint_max: u16) -> Option<u32> {
    if !solo_rate_supported(rate_hz) {
        return None;
    }
    // ceil(rate / 8000) - 1 and floor(rate / 8000) + 1, without rounding
    // the nominal rate first. At 44.1 kHz this admits 5 or 6, never 4 or 7.
    let min_frames = (rate_hz - 1) / 8_000;
    let max_frames = rate_hz / 8_000 + 1;
    if frames < min_frames || frames > max_frames {
        return None;
    }
    let bytes = frames * 8;
    if bytes > u32::from(endpoint_max) {
        return None;
    }
    Some(bytes)
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn nominal_value_is_within_half_a_q16_16_unit_at_every_solo_rate() {
        let rate: u32 = kani::any();
        let value = solo_nominal_q16_16(rate);
        assert_eq!(
            value.is_some(),
            matches!(rate, 44_100 | 48_000 | 88_200 | 96_000 | 176_400 | 192_000)
        );
        if let Some(bits) = value {
            let represented = u64::from(bits) * 8_000;
            let exact = u64::from(rate) * 65_536;
            assert!(represented.abs_diff(exact) < 4_000);
            kani::cover!(represented < exact);
            kani::cover!(represented == exact);
            kani::cover!(represented > exact);
        }
        kani::cover!(rate == u32::MAX && value.is_none());
    }

    #[kani::proof]
    fn playback_packet_admits_exactly_the_rate_and_endpoint_window() {
        let rate: u32 = kani::any();
        let frames: u32 = kani::any();
        let limit: u16 = kani::any();
        let result = solo_playback_packet_bytes(rate, frames, limit);
        let supported = matches!(rate, 44_100 | 48_000 | 88_200 | 96_000 | 176_400 | 192_000);
        let delta = (u64::from(frames) * 8_000).abs_diff(u64::from(rate));
        let bytes = u64::from(frames) * 8;
        let admitted = supported && delta <= 8_000 && bytes <= u64::from(limit);
        kani::assert(
            result.map(u64::from) == admitted.then_some(bytes),
            "exact per-interval frame tolerance and endpoint byte limit",
        );
        kani::cover!(rate == 44_100 && frames == 6 && result == Some(48));
        kani::cover!(rate == 48_000 && frames == 5 && result == Some(40));
        kani::cover!(rate == 192_000 && limit == 200 && result == Some(200));
        kani::cover!(rate == 192_000 && frames == 25 && limit == 199 && result.is_none());
    }
}

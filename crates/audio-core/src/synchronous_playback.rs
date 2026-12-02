use super::solo_rate_supported;
#[cfg(creusot)]
use creusot_std::prelude::{DeepModel, PartialEq, ensures, logic, requires};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Fractional frame clock for one synchronous Solo playback stream.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct SoloPlaybackClock {
    rate_hz: u32,
    // Fraction of a frame still owed, in units of 1/8000 frame.
    remainder: u32,
}

#[cfg(creusot)]
impl DeepModel for SoloPlaybackClock {
    type DeepModelTy = (u32, u32);
    #[logic]
    fn deep_model(self) -> Self::DeepModelTy {
        (self.rate_hz, self.remainder)
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    impl SoloPlaybackClock {
        pub closed spec fn rate(self) -> int { self.rate_hz as int }
        pub closed spec fn phase(self) -> int { self.remainder as int }
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl SoloPlaybackClock {
    /// Begin at phase zero if the rate is supported and even the largest
    /// packet fits the validated OUT endpoint. Supply its per-packet byte
    /// limit, regardless of how many packets the URB groups together.
    #[must_use]
    #[cfg_attr(creusot, ensures((result != None) == (
        (rate_hz@ == 44100 || rate_hz@ == 48000 || rate_hz@ == 88200 ||
         rate_hz@ == 96000 || rate_hz@ == 176400 || rate_hz@ == 192000) &&
         8 * ((rate_hz@ + 7999) / 8000) <= endpoint_max@
    )))]
    #[cfg_attr(creusot, ensures(match result {
        Some(c) => c.rate_hz == rate_hz && c.remainder == 0u32,
        None => true,
    }))]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures result.is_some() == ((rate_hz == 44100 || rate_hz == 48000 ||
            rate_hz == 88200 || rate_hz == 96000 || rate_hz == 176400 || rate_hz == 192000) &&
            8 * ((rate_hz as int + 7999) / 8000) <= endpoint_max as int),
            match result {
                Some(c) => c.rate() == rate_hz && c.phase() == 0,
                None => true,
            },
    ))]
    pub fn new(rate_hz: u32, endpoint_max: u16) -> Option<Self> {
        if !solo_rate_supported(rate_hz) {
            return None;
        }
        let largest_packet = ((rate_hz - 1) / 8_000 + 1) * 8;
        if largest_packet > u32::from(endpoint_max) {
            return None;
        }
        Some(Self {
            rate_hz,
            remainder: 0,
        })
    }

    /// Plan one 125 µs interval, returning its stereo frame count and the
    /// successor to use for the following interval. Keep the original clock
    /// until the caller commits its packet or entire prepared URB. Continue
    /// from that successor across URBs; a new stream starts with [`Self::new`].
    #[must_use]
    #[cfg_attr(creusot, requires(self.rate_hz@ <= 192000 && self.remainder@ < 8000))]
    #[cfg_attr(creusot, ensures({
        let (frames, next) = result;
        next.rate_hz == self.rate_hz && next.remainder@ < 8000 &&
        8000 * frames@ + next.remainder@ == self.remainder@ + self.rate_hz@ &&
        self.rate_hz@ / 8000 <= frames@ && frames@ <= (self.rate_hz@ + 7999) / 8000
    }))]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires self.rate() <= 192000, self.phase() < 8000,
        ensures ({
            let (frames, next) = result;
            &&& next.rate() == self.rate() && 0 <= next.phase() < 8000
            &&& 8000 * frames as int + next.phase() == self.phase() + self.rate()
            &&& self.rate() / 8000 <= frames <= (self.rate() + 7999) / 8000
        }),
    ))]
    pub fn plan_packet(self) -> (u32, Self) {
        let credit = self.remainder + self.rate_hz;
        (
            credit / 8_000,
            Self {
                remainder: credit % 8_000,
                ..self
            },
        )
    }
}

// Induction step on the actual packet planner. The interval count and frame
// total are ghost integers, so the stream does not need a lifetime counter.
#[cfg(verus_keep_ghost)]
verus! {
    fn check_window_step(
        clock: SoloPlaybackClock, Ghost(initial): Ghost<nat>,
        Ghost(intervals): Ghost<nat>, Ghost(sent): Ghost<nat>,
    ) -> (out: (u32, SoloPlaybackClock))
        requires
            initial < 8000, clock.rate_hz <= 192000, clock.remainder < 8000,
            sent * 8000 + clock.remainder == initial + intervals * clock.rate_hz,
        ensures ({
            let (frames, next) = out;
            let nominal = (intervals + 1) * clock.rate_hz;
            &&& next.rate_hz == clock.rate_hz && next.remainder < 8000
            &&& (sent + frames) * 8000 + next.remainder == initial + nominal
            &&& sent + frames == (initial + nominal) / 8000
            &&& nominal / 8000 <= sent + frames <= (nominal + 7999) / 8000
        }),
    {
        let out = clock.plan_packet();
        proof {
            assert((intervals + 1) * clock.rate_hz == intervals * clock.rate_hz + clock.rate_hz)
                by (nonlinear_arith);
        }
        out
    }
}

#[cfg(kani)]
impl kani::Arbitrary for SoloPlaybackClock {
    fn any() -> Self {
        let rate_hz = kani::any();
        let remainder = kani::any();
        kani::assume(solo_rate_supported(rate_hz) && remainder < 8_000);
        Self { rate_hz, remainder }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::solo_playback_packet_bytes;

    #[kani::proof]
    fn configured_clock_plans_an_admitted_packet_and_carries_exact_credit() {
        let rate: u32 = kani::any();
        let endpoint_max: u16 = kani::any();
        let clock = SoloPlaybackClock::new(rate, endpoint_max);
        let supported = matches!(rate, 44_100 | 48_000 | 88_200 | 96_000 | 176_400 | 192_000);
        let largest_bytes = u64::from(rate).div_ceil(8_000) * 8;
        kani::assert(
            clock.is_some() == (supported && largest_bytes <= u64::from(endpoint_max)),
            "configure exactly when every synchronous packet fits",
        );
        kani::cover!(clock.is_none() && rate == 44_100 && endpoint_max == 47);
        if let Some(clock) = clock {
            kani::assert(
                clock.rate_hz == rate && clock.remainder == 0,
                "phase-zero start",
            );
            let remainder: u32 = kani::any();
            kani::assume(remainder < 8_000);
            let (frames, next) = SoloPlaybackClock { remainder, ..clock }.plan_packet();
            kani::assert(
                solo_playback_packet_bytes(rate, frames, endpoint_max) == Some(frames * 8),
                "every phase yields an admitted whole packet",
            );
            kani::assert(
                next.rate_hz == rate
                    && next.remainder < 8_000
                    && u64::from(frames) * 8_000 + u64::from(next.remainder)
                        == u64::from(remainder) + u64::from(rate),
                "preserve all fractional credit",
            );
            kani::cover!(rate == 44_100 && frames == 5 && next.remainder > 0);
            kani::cover!(rate == 44_100 && frames == 6 && next.remainder == 0);
            kani::cover!(rate == 192_000 && endpoint_max == 192 && frames == 24);
        }
    }
}

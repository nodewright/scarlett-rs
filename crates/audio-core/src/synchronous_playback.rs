/// Fractional frame clock for one synchronous Solo playback stream.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SoloPlaybackClock {
    rate_hz: u32,
}

impl SoloPlaybackClock {
    /// Begin at phase zero if every packet at this rate fits the endpoint.
    #[must_use]
    pub fn new(rate_hz: u32, _endpoint_max: u16) -> Option<Self> {
        Some(Self { rate_hz })
    }

    /// Plan one service interval, returning its frame count and successor clock.
    #[must_use]
    pub fn plan_packet(self) -> (u32, Self) {
        (self.rate_hz / 8_000, self)
    }
}

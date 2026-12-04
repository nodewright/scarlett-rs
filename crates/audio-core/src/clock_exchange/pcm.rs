use super::ClockReader;
use crate::SoloEndpoint;
use crate::probe_startup::SoloWithDuplexPcm;
use crate::solo_control::solo_clock_range_supports;

/// Owned list of discrete sampling rates observed for one private substream.
#[derive(Debug, Eq, PartialEq)]
pub struct SoloPcmRates {
    hz: [u32; 6],
    count: usize,
}

impl SoloPcmRates {
    /// Rates in ascending order, in hertz. May be empty for a valid RANGE.
    #[must_use]
    pub fn as_slice(&self) -> &[u32] {
        &self.hz[..self.count]
    }

    fn from_range(count: u16, table: &[u8]) -> Option<Self> {
        let mut rates = Self {
            hz: [0; 6],
            count: 0,
        };
        for hz in [44_100, 48_000, 88_200, 96_000, 176_400, 192_000] {
            if solo_clock_range_supports(count, table, hz)? {
                rates.hz[rates.count] = hz;
                rates.count += 1;
            }
        }
        Some(rates)
    }
}

impl<C, Card> SoloWithDuplexPcm<C, Card> {
    /// Read the supported Solo rates on this direction's linked clock.
    /// Supply a sleepable, serialized reader on this same powered attachment.
    /// The count and full table are sampled once. `None` means unavailable;
    /// a valid table can yield an empty list. This does not observe the
    /// current rate or clock validity, or change any device setting.
    ///
    /// # Errors
    /// Returns the first transport error without retrying.
    pub fn read_pcm_rates<T: ClockReader>(
        &self,
        direction: SoloEndpoint,
        transport: &mut T,
    ) -> Result<Option<SoloPcmRates>, T::Error> {
        let config = &self.interfaces.configuration;
        let clock = match direction {
            SoloEndpoint::Playback => config.playback_clock,
            SoloEndpoint::Capture => config.capture_clock,
        };
        Ok(clock
            .range_reply(transport)?
            .and_then(|(count, table)| SoloPcmRates::from_range(count, table)))
    }
}

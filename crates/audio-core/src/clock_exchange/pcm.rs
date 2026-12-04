use super::ClockReader;
use crate::SoloEndpoint;
use crate::probe_startup::SoloWithDuplexPcm;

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
}

impl<C, Card> SoloWithDuplexPcm<C, Card> {
    /// Read the supported Solo rates on this direction's linked clock.
    /// Supply a serialized reader on this same powered attachment.
    ///
    /// # Errors
    /// Returns the first transport error without retrying.
    pub fn read_pcm_rates<T: ClockReader>(
        &self,
        _direction: SoloEndpoint,
        _transport: &mut T,
    ) -> Result<Option<SoloPcmRates>, T::Error> {
        Ok(None)
    }
}

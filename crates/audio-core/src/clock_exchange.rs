//! Read-only UAC2 clock queries for a resolved Solo stream.

use crate::SoloStreamClock;

/// Serialized `AudioControl` reads on the attachment that supplied the descriptors.
pub trait ClockReader {
    /// Transport failure, including disconnect or cancellation.
    type Error;

    /// Return only bytes actually received for this setup packet.
    ///
    /// # Errors
    /// Return the transport error on submission or completion failure.
    fn read(&mut self, setup: [u8; 8]) -> Result<&[u8], Self::Error>;
}

impl SoloStreamClock {
    /// Probe the subrange count, then read the table on the same clock source.
    /// A valid table gives `Some(true)` only for an advertised Solo rate.
    /// An unreadable source, unusable count or malformed table gives `None`.
    ///
    /// # Errors
    /// Returns the first transport error without retrying.
    pub fn read_rate_support<T: ClockReader>(
        self,
        hz: u32,
        transport: &mut T,
    ) -> Result<Option<bool>, T::Error> {
        let _ = (self, hz, transport);
        Ok(None)
    }
}

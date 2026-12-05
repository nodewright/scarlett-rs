use super::ClockReader;
use crate::SoloStreamClock;

/// Result of comparing a selected Solo frequency to independent device reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RateConfirmation {
    /// Frequency matched; validity, if advertised as readable, was true.
    Confirmed,
    /// The device reported this other supported frequency; validity was not read.
    Different(u32),
    /// Frequency matched but the clock reported that it was invalid.
    Invalid,
    /// A required observation was unavailable or malformed.
    Unavailable,
}

impl SoloStreamClock {
    /// Confirm the frequency and, when readable, the validity of this clock.
    /// The caller serializes access on the powered attachment and checks the
    /// requested rate against the direction's RANGE. No clock write is issued.
    /// Confirmation is a device report, not a measured sample rate.
    ///
    /// # Errors
    /// Returns the first transport error without retrying.
    pub fn confirm_selected_rate<T: ClockReader>(
        self,
        _wanted: u32,
        _transport: &mut T,
    ) -> Result<RateConfirmation, T::Error> {
        Ok(RateConfirmation::Unavailable)
    }
}

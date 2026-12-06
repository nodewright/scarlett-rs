use super::{ClockReader, RateConfirmation};
use crate::SoloStreamClock;
use crate::solo_control::{ClockFrequencyWrite, clock_frequency_write};

/// Serialized clock I/O on one powered attachment.
pub trait ClockWriter: ClockReader {
    /// Submit both stages of one synchronous frequency write. Return the actual
    /// completed data-stage byte count, including zero on an empty completion.
    ///
    /// # Errors
    /// Return the original transport error on submission or completion failure.
    fn write_frequency(&mut self, request: ClockFrequencyWrite) -> Result<usize, Self::Error>;
}

/// A clock-selection failure before a final device observation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RateSelectionError<E> {
    /// Changing the observed rate requires both directions to be idle.
    Busy,
    /// The resolved clock or requested Solo rate does not permit the write.
    UnsupportedWrite,
    /// The transfer reported this byte count instead of completing four bytes.
    InvalidWriteCount(usize),
    /// First error from the attachment's transport.
    Transport(E),
}

impl SoloStreamClock {
    /// Select `wanted` for `HW_PARAMS` and return its independent readback.
    /// The caller checks this direction's RANGE and peer reservations, holds
    /// the powered attachment, and serializes both directions throughout the
    /// call. `idle` permits a write only while neither direction is active.
    /// A reported match is not a measurement of the hardware frequency.
    ///
    /// # Errors
    /// Returns the first failure without retrying. An unsuccessful OUT leaves
    /// the actual frequency unknown. A later call begins with a fresh read.
    pub fn select_rate<T: ClockWriter>(
        self,
        wanted: u32,
        idle: bool,
        transport: &mut T,
    ) -> Result<RateConfirmation, RateSelectionError<T::Error>> {
        let observed = self
            .confirm_selected_rate(wanted, transport)
            .map_err(RateSelectionError::Transport)?;
        if !matches!(observed, RateConfirmation::Different(_)) {
            return Ok(observed);
        }
        if !idle {
            return Err(RateSelectionError::Busy);
        }
        let request = clock_frequency_write(
            self.control_interface,
            self.source_id,
            self.source_controls,
            wanted,
        )
        .ok_or(RateSelectionError::UnsupportedWrite)?;
        let completed = transport
            .write_frequency(request)
            .map_err(RateSelectionError::Transport)?;
        if completed != request.data.len() {
            return Err(RateSelectionError::InvalidWriteCount(completed));
        }
        self.confirm_selected_rate(wanted, transport)
            .map_err(RateSelectionError::Transport)
    }
}

#[cfg(kani)]
mod proofs;

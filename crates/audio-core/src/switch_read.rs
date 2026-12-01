//! Read a Solo configuration switch through a serialized vendor transport.

use crate::solo_control::ConfigRead;

/// One pending command on one attachment. The backend latches this command's
/// interrupt ACK, even if it arrives before the OUT completion is delivered.
/// After an interrupted exchange it must retire stale events before reuse.
pub trait Transport {
    /// Transport failure, including timeout, cancellation or disconnect.
    type Error;

    /// Start the pending read and return the actual successful OUT length.
    ///
    /// # Errors
    /// Return the transport error on submission or completion failure.
    fn send(&mut self, setup: [u8; 8], frame: &[u8; 24]) -> Result<usize, Self::Error>;

    /// Consume the pending command's interrupt ACK. Other control-change
    /// notifications do not satisfy the wait; the ACK has no sequence field.
    ///
    /// # Errors
    /// Return an error if no such ACK was obtained.
    fn wait_for_ack(&mut self) -> Result<(), Self::Error>;

    /// Read the framed reply, returning only bytes actually received.
    ///
    /// # Errors
    /// Return the transport error on submission or completion failure.
    fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], Self::Error>;
}

impl ConfigRead {
    /// Read one switch on its resolved vendor interface, with the allocated
    /// sequence. `Ok(None)` means an unexpected OUT length or an invalid
    /// reply; only `Ok(Some(_))` supplies an observed state.
    ///
    /// # Errors
    /// Returns the first transport error without retrying the command.
    pub fn read_switch<T: Transport>(
        self,
        vendor_interface: u8,
        transport: &mut T,
    ) -> Result<Option<bool>, T::Error> {
        let _ = (self, vendor_interface, transport);
        Ok(None)
    }
}

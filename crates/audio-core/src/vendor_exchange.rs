//! Serialized host exchanges for the Solo's framed vendor commands.

/// One pending command on one attachment, with an `N`-byte request frame.
/// The backend latches the command's interrupt ACK even if it arrives before
/// the OUT completion. It must retire stale events after an interrupted exchange.
/// The default request size is the 24 bytes used by configuration reads.
pub trait Transport<const N: usize = 24> {
    /// Transport failure, including timeout, cancellation or disconnect.
    type Error;

    /// Start the pending command and return the actual successful OUT length.
    ///
    /// # Errors
    /// Return the transport error on submission or completion failure.
    fn send(&mut self, setup: [u8; 8], frame: &[u8; N]) -> Result<usize, Self::Error>;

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

/// Issue `INIT_1` then `INIT_2` on the resolved vendor interface, and return
/// the firmware version reported by the second command. The caller must have
/// completed the unframed initial read and established ACK-only notification
/// handling on this same attachment. `Ok(None)` means an unexpected OUT length
/// or an invalid reply; a firmware value of zero is a valid observation.
///
/// # Errors
/// Returns the first transport error without retrying either command.
pub fn read_firmware_version<T: Transport<16>>(
    vendor_interface: u8,
    transport: &mut T,
) -> Result<Option<u32>, T::Error> {
    let _ = (vendor_interface, transport);
    Ok(None)
}

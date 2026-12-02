//! Serialized host exchanges for the Solo's framed vendor commands.

use crate::solo_control::vendor_ep0::{CommandSetup, ReadCommand};
use crate::solo_control::{
    INIT_1_REQUEST, INIT_2_REQUEST, decode_init_2_firmware_version, valid_init_1_reply,
};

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

/// Startup operations on the same Solo attachment as the framed transport.
pub trait InitializationTransport: Transport<16> {
    /// Perform the unframed EP0 IN and return the actual byte count.
    ///
    /// # Errors
    /// Return the transport error on submission or completion failure.
    fn read_initial(&mut self, setup: [u8; 8]) -> Result<usize, Self::Error>;

    /// Establish ACK-only interrupt handling on the resolved vendor interface.
    /// Start with stale events excluded. Do not deliver control-change hints.
    ///
    /// # Errors
    /// Return an error if the receiver is not ready for a new command.
    fn start_ack_only(&mut self, vendor_interface: u8) -> Result<(), Self::Error>;
}

/// Initialize a freshly probed vendor interface and read its firmware version.
///
/// # Errors
/// Returns the first backend error without retry.
pub fn initialize_vendor_interface<T: InitializationTransport>(
    _vendor_interface: u8,
    _transport: &mut T,
) -> Result<Option<u32>, T::Error> {
    Ok(None)
}

pub(crate) fn exchange<const N: usize, T: Transport<N>>(
    transport: &mut T,
    setup: CommandSetup,
    frame: [u8; N],
) -> Result<Option<&[u8]>, T::Error> {
    if transport.send(setup.send, &frame)? != N {
        return Ok(None);
    }
    transport.wait_for_ack()?;
    transport.receive(setup.receive).map(Some)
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
    let first = exchange(
        transport,
        ReadCommand::Init1.setup(vendor_interface),
        INIT_1_REQUEST,
    )?;
    if !first.is_some_and(valid_init_1_reply) {
        return Ok(None);
    }
    let second = exchange(
        transport,
        ReadCommand::Init2.setup(vendor_interface),
        INIT_2_REQUEST,
    )?;
    Ok(second.and_then(decode_init_2_firmware_version))
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[derive(Clone, Copy)]
    struct Completion<'a> {
        sent: Result<usize, u8>,
        ack: Result<(), u8>,
        reply: Result<&'a [u8], u8>,
    }

    impl Completion<'_> {
        fn symbolic() -> Self {
            Self {
                sent: kani::any(),
                ack: kani::any(),
                reply: if kani::any() {
                    Ok(kani::arbitrary::any_slice_ref_unbounded::<u8>())
                } else {
                    Err(kani::any())
                },
            }
        }
    }

    struct Recorder<'a> {
        interface: u8,
        calls: usize,
        commands: [Completion<'a>; 2],
    }

    impl Transport<16> for Recorder<'_> {
        type Error = u8;

        fn send(&mut self, setup: [u8; 8], frame: &[u8; 16]) -> Result<usize, u8> {
            kani::assert(matches!(self.calls, 0 | 3), "send in order, at most twice");
            let cmd = if self.calls == 0 { 0 } else { 2 };
            kani::assert(
                *frame == [cmd, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]
                    && setup == [0x21, 2, 0, 0, self.interface, 0, 16, 0],
                "send the current initialization command at sequence one",
            );
            let sent = self.commands[self.calls / 3].sent;
            self.calls += 1;
            sent
        }

        fn wait_for_ack(&mut self) -> Result<(), u8> {
            kani::assert(matches!(self.calls, 1 | 4), "wait once after each OUT");
            let ack = self.commands[self.calls / 3].ack;
            self.calls += 1;
            ack
        }

        fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], u8> {
            kani::assert(matches!(self.calls, 2 | 5), "receive once after each ACK");
            let length = if self.calls == 2 { 16 } else { 100 };
            kani::assert(
                setup == [0xa1, 3, 0, 0, self.interface, 0, length, 0],
                "request the reply length for this command on this interface",
            );
            let reply = self.commands[self.calls / 3].reply;
            self.calls += 1;
            reply
        }
    }

    fn expected_step(input: Completion<'_>) -> (usize, Result<Option<&[u8]>, u8>) {
        match (input.sent, input.ack, input.reply) {
            (Err(error), _, _) => (1, Err(error)),
            (Ok(n), _, _) if n != 16 => (1, Ok(None)),
            (_, Err(error), _) => (2, Err(error)),
            (_, _, reply) => (3, reply.map(Some)),
        }
    }

    #[kani::proof]
    #[kani::unwind(17)] // fixed 16-byte request and header comparisons
    fn firmware_requires_both_ordered_framed_exchanges() {
        let commands = [Completion::symbolic(), Completion::symbolic()];
        let mut io = Recorder {
            interface: kani::any(),
            calls: 0,
            commands,
        };
        let actual = read_firmware_version(io.interface, &mut io);
        let (first_calls, first) = expected_step(commands[0]);
        let (calls, expected) = match first {
            Err(error) => (first_calls, Err(error)),
            Ok(Some(reply)) if valid_init_1_reply(reply) => {
                let (calls, second) = expected_step(commands[1]);
                (
                    3 + calls,
                    second.map(|bytes| bytes.and_then(decode_init_2_firmware_version)),
                )
            }
            _ => (first_calls, Ok(None)),
        };
        kani::assert(
            io.calls == calls && actual == expected,
            "stop at the first invalid stage and return only the second decoded firmware",
        );
        kani::cover!(io.calls == 3 && actual == Ok(None));
        kani::cover!(io.calls == 5 && actual.is_err());
        kani::cover!(actual == Ok(Some(0)));
        kani::cover!(actual == Ok(Some(u32::MAX)));
    }
}

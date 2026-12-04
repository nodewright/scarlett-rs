//! Startup and serialized host exchanges on the Solo's vendor interface.

use crate::solo_control::vendor_ep0::{CommandSetup, ReadCommand, initial_read_setup};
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

/// A probe backend that can quiesce even a partially started ACK receiver.
pub trait ProbeTransport: InitializationTransport {
    /// Close receiver admission and wait for its outstanding callbacks and
    /// work before returning. Valid after any attempt to start ACK polling,
    /// even one that failed before queuing anything.
    fn stop_ack_and_join(&mut self);
}

/// Initialize the resolved vendor interface for one fresh Solo attachment.
/// `Ok(Some(firmware))` leaves ACK-only polling running. The caller must
/// quiesce it on any later probe failure or disconnect. `Ok(None)` or `Err`
/// after a startup attempt calls [`ProbeTransport::stop_ack_and_join`]
/// before returning. Receiver cleanup does not undo commands on the device.
/// The caller excludes competing startup, holds the attachment and its power
/// reference, and must not hold any lock needed by the join.
///
/// # Errors
/// Return the original backend error after any required receiver cleanup.
pub fn probe_vendor_interface<T: ProbeTransport>(
    vendor_interface: u8,
    transport: &mut T,
) -> Result<Option<u32>, T::Error> {
    initialize_with_cleanup(vendor_interface, transport, T::stop_ack_and_join)
}

/// Initialize a freshly probed vendor interface and read its firmware version.
/// The first IN requests 24 opaque bytes. A successful short read, including
/// zero bytes, permits ACK-only startup; a reported length above 24 gives
/// `Ok(None)`. Only the subsequent framed exchange can report firmware.
/// The caller starts with notifications disabled and owns probe unwind,
/// including cleanup of partially started polling. Success leaves the
/// receiver in ACK-only mode until the caller has created the controls.
/// Use [`probe_vendor_interface`] for automatic receiver cleanup on failure.
///
/// # Errors
/// Returns the first backend error without retry.
pub fn initialize_vendor_interface<T: InitializationTransport>(
    vendor_interface: u8,
    transport: &mut T,
) -> Result<Option<u32>, T::Error> {
    initialize_with_cleanup(vendor_interface, transport, |_| {})
}

fn initialize_with_cleanup<T: InitializationTransport>(
    vendor_interface: u8,
    transport: &mut T,
    on_receiver_failure: impl FnOnce(&mut T),
) -> Result<Option<u32>, T::Error> {
    if transport.read_initial(initial_read_setup(vendor_interface))? > 24 {
        return Ok(None);
    }
    let result = transport
        .start_ack_only(vendor_interface)
        .and_then(|()| read_firmware_version(vendor_interface, transport));
    if !matches!(result, Ok(Some(_))) {
        on_receiver_failure(transport);
    }
    result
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
        startup_calls: u8,
        initial: Result<usize, u8>,
        ready: Result<(), u8>,
        calls: usize,
        commands: [Completion<'a>; 2],
        stopped_after: Option<usize>,
    }

    impl Recorder<'_> {
        fn symbolic() -> Self {
            Self {
                interface: kani::any(),
                startup_calls: 0,
                initial: kani::any(),
                ready: kani::any(),
                calls: 0,
                commands: [Completion::symbolic(), Completion::symbolic()],
                stopped_after: None,
            }
        }
    }

    impl InitializationTransport for Recorder<'_> {
        fn read_initial(&mut self, setup: [u8; 8]) -> Result<usize, u8> {
            kani::assert(
                self.startup_calls == 0
                    && self.calls == 0
                    && setup == [0xa1, 0, 0, 0, self.interface, 0, 24, 0],
                "first request is the unframed IN on this interface",
            );
            self.startup_calls += 1;
            self.initial
        }

        fn start_ack_only(&mut self, interface: u8) -> Result<(), u8> {
            kani::assert(
                self.startup_calls == 1
                    && self.calls == 0
                    && interface == self.interface
                    && matches!(self.initial, Ok(0..=24)),
                "start ACK-only handling once after a successful unframed IN",
            );
            self.startup_calls += 1;
            self.ready
        }
    }

    impl ProbeTransport for Recorder<'_> {
        fn stop_ack_and_join(&mut self) {
            assert_eq!(self.startup_calls, 2);
            assert!(self.stopped_after.replace(self.calls).is_none());
        }
    }

    impl Transport<16> for Recorder<'_> {
        type Error = u8;

        fn send(&mut self, setup: [u8; 8], frame: &[u8; 16]) -> Result<usize, u8> {
            kani::assert(
                self.startup_calls == 2 && self.ready.is_ok(),
                "receiver ready before OUT",
            );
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

    fn expected_firmware(commands: [Completion<'_>; 2]) -> (usize, Result<Option<u32>, u8>) {
        let (first_calls, first) = expected_step(commands[0]);
        match first {
            Err(error) => (first_calls, Err(error)),
            Ok(Some(reply)) if valid_init_1_reply(reply) => {
                let (calls, second) = expected_step(commands[1]);
                (
                    3 + calls,
                    second.map(|bytes| bytes.and_then(decode_init_2_firmware_version)),
                )
            }
            _ => (first_calls, Ok(None)),
        }
    }

    #[kani::proof]
    #[kani::unwind(17)] // fixed 16-byte request and header comparisons
    fn firmware_requires_both_ordered_framed_exchanges() {
        let mut io = Recorder::symbolic();
        // This entry point starts after the receiver is ready.
        io.startup_calls = 2;
        io.ready = Ok(());
        let actual = read_firmware_version(io.interface, &mut io);
        let (calls, expected) = expected_firmware(io.commands);
        kani::assert(
            io.calls == calls && actual == expected,
            "stop at the first invalid stage and return only the second decoded firmware",
        );
        kani::cover!(io.calls == 3 && actual == Ok(None));
        kani::cover!(io.calls == 5 && actual.is_err());
        kani::cover!(actual == Ok(Some(0)));
        kani::cover!(actual == Ok(Some(u32::MAX)));
    }

    fn expected_startup(io: &Recorder<'_>) -> (u8, usize, Result<Option<u32>, u8>) {
        match (io.initial, io.ready) {
            (Err(error), _) => (1, 0, Err(error)),
            (Ok(length), _) if length > 24 => (1, 0, Ok(None)),
            (Ok(_), Err(error)) => (2, 0, Err(error)),
            (Ok(_), Ok(())) => {
                let (calls, result) = expected_firmware(io.commands);
                (2, calls, result)
            }
        }
    }

    #[kani::proof]
    #[kani::unwind(17)]
    fn vendor_startup_precedes_both_firmware_commands() {
        let mut io = Recorder::symbolic();
        let actual = initialize_vendor_interface(io.interface, &mut io);
        let expected = expected_startup(&io);
        kani::assert(
            (io.startup_calls, io.calls, actual) == expected,
            "only successful startup admits framed commands and their firmware result",
        );
        kani::cover!(io.initial == Ok(usize::MAX) && io.calls == 0);
        kani::cover!(io.initial == Ok(24) && io.ready.is_err() && actual.is_err());
        kani::cover!(io.initial == Ok(0) && actual == Ok(Some(0)));
        kani::cover!(io.initial == Ok(23) && actual == Ok(Some(u32::MAX)));
        kani::cover!(io.calls == 6 && actual.is_err());
    }

    #[kani::proof]
    #[kani::unwind(17)]
    fn unsuccessful_probe_joins_exactly_the_attempted_receiver() {
        let mut io = Recorder::symbolic();
        let (startup, framed, expected) = expected_startup(&io);
        let result = probe_vendor_interface(io.interface, &mut io);
        assert_eq!(
            (io.startup_calls, io.calls, result),
            (startup, framed, expected)
        );
        let attempted = matches!(io.initial, Ok(0..=24));
        let must_join = attempted && !matches!(expected, Ok(Some(_)));
        assert_eq!(io.stopped_after, must_join.then_some(framed));
        kani::cover!(!attempted && result == Ok(None) && io.stopped_after.is_none());
        kani::cover!(io.ready.is_err() && io.stopped_after == Some(0));
        kani::cover!(result.is_err() && io.stopped_after == Some(6));
        kani::cover!(result == Ok(None) && io.stopped_after == Some(6));
        kani::cover!(result == Ok(Some(0)) && io.stopped_after.is_none());
    }
}

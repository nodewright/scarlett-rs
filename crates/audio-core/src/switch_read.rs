//! Read a Solo configuration switch through a serialized vendor transport.

use crate::solo_control::ConfigRead;
use crate::solo_control::vendor_ep0::ReadCommand;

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
        let setup = ReadCommand::ConfigByte.setup(vendor_interface);
        let frame = self.encode();
        if transport.send(setup.send, &frame)? != frame.len() {
            return Ok(None);
        }
        transport.wait_for_ack()?;
        let received = transport.receive(setup.receive)?;
        Ok(self.decode_switch(0, received))
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::solo_control::ConfigItem;

    struct Recorder<'a> {
        interface: u8,
        read: ConfigRead,
        sent: Result<usize, u8>,
        ack: Result<(), u8>,
        reply: Result<&'a [u8], u8>,
        calls: u8,
    }

    impl Transport for Recorder<'_> {
        type Error = u8;

        fn send(&mut self, setup: [u8; 8], frame: &[u8; 24]) -> Result<usize, u8> {
            kani::assert(self.calls == 0, "send once before any other operation");
            let register = match self.read.item {
                ConfigItem::Msd => 4,
                ConfigItem::DirectMonitor => 7,
                ConfigItem::InputLevel => 8,
                ConfigItem::Air => 9,
            };
            let [lo, hi] = self.read.sequence.to_le_bytes();
            kani::assert(
                setup == [0x21, 2, 0, 0, self.interface, 0, 24, 0]
                    && *frame
                        == [
                            0, 0, 128, 0, 8, 0, lo, hi, 0, 0, 0, 0, 0, 0, 0, 0, register, 0, 0, 0,
                            1, 0, 0, 0,
                        ],
                "send GET_DATA for the selected item and sequence",
            );
            self.calls = 1;
            self.sent
        }

        fn wait_for_ack(&mut self) -> Result<(), u8> {
            kani::assert(
                self.calls == 1 && self.sent == Ok(24),
                "await ACK only after complete OUT",
            );
            self.calls = 2;
            self.ack
        }

        fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], u8> {
            kani::assert(
                self.calls == 2
                    && self.ack.is_ok()
                    && setup == [0xa1, 3, 0, 0, self.interface, 0, 17, 0],
                "read the framed reply on the same interface only after ACK",
            );
            self.calls = 3;
            self.reply
        }
    }

    #[kani::proof]
    #[kani::unwind(25)] // compare the 24-byte request and 16-byte reply header
    fn switch_read_stops_at_the_first_incomplete_stage() {
        let read = ConfigRead {
            item: kani::any(),
            sequence: kani::any(),
        };
        let bytes = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let mut transport = Recorder {
            interface: kani::any(),
            read,
            sent: kani::any(),
            ack: kani::any(),
            reply: if kani::any() {
                Ok(bytes)
            } else {
                Err(kani::any())
            },
            calls: 0,
        };
        let actual = read.read_switch(transport.interface, &mut transport);
        let (calls, expected) = match (transport.sent, transport.ack, transport.reply) {
            (Err(error), _, _) => (1, Err(error)),
            (Ok(n), _, _) if n != 24 => (1, Ok(None)),
            (_, Err(error), _) => (2, Err(error)),
            (_, _, Err(error)) => (3, Err(error)),
            (_, _, Ok(reply)) => (3, Ok(read.decode_switch(0, reply))),
        };
        kani::assert(
            transport.calls == calls && actual == expected,
            "exact stage count and switch observation or first error",
        );
        kani::cover!(transport.sent == Ok(23) && transport.calls == 1);
        kani::cover!(transport.calls == 2 && actual.is_err());
        kani::cover!(transport.calls == 3 && actual == Ok(None));
        kani::cover!(transport.calls == 3 && actual == Ok(Some(false)));
        kani::cover!(transport.calls == 3 && actual == Ok(Some(true)));
    }
}

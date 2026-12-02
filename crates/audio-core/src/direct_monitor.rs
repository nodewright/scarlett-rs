//! Serialized Direct Monitor change and readback on the Solo Gen 3.

use crate::solo_control::vendor_ep0::{config_byte_write_setup, switch_activation_setup};
use crate::solo_control::{
    ConfigItem, ConfigRead, encode_direct_monitor_write, valid_switch_activation_reply,
};
use crate::vendor_exchange::{Transport, exchange};
use audio_proto::{Capability, DeviceCaps};

/// Desired state and the sequences allocated by the transport for this change.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct DirectMonitorChange {
    /// Desired state of the Solo's single Direct Monitor switch.
    pub enabled: bool,
    /// Sequence for the whole-byte `SET_DATA` upload.
    pub upload_sequence: u16,
    /// Sequence for the `DATA_CMD` activation.
    pub activation_sequence: u16,
    /// Sequence for the independent `GET_DATA` readback.
    pub readback_sequence: u16,
}

/// What the change established about the switch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    /// The established mask lacks Direct Monitor. No transfer was issued.
    Unsupported,
    /// An incomplete or invalid exchange supplied no switch observation.
    Unknown,
    /// State observed by readback, which may differ from the requested state.
    Observed(bool),
}

impl DirectMonitorChange {
    /// Upload and activate Direct Monitor, then read the current switch value.
    /// Supply the established capabilities and resolved vendor interface for
    /// the same attachment. The backend serializes all three exchanges.
    /// After an incomplete change the device may already have applied it.
    ///
    /// # Errors
    /// Returns the first transport error without retrying or rolling back.
    pub fn apply<T, E>(
        self,
        caps: DeviceCaps,
        vendor_interface: u8,
        transport: &mut T,
    ) -> Result<Outcome, E>
    where
        T: Transport<25, Error = E> + Transport<20, Error = E> + Transport<24, Error = E>,
    {
        if !caps.supports(Capability::DirectMonitor) {
            return Ok(Outcome::Unsupported);
        }
        let item = ConfigItem::DirectMonitor;
        let upload = encode_direct_monitor_write(self.upload_sequence, self.enabled);
        let Some(reply) = exchange(transport, config_byte_write_setup(vendor_interface), upload)?
        else {
            return Ok(Outcome::Unknown);
        };
        let Some(activation) =
            item.encode_switch_activation(self.upload_sequence, 0, reply, self.activation_sequence)
        else {
            return Ok(Outcome::Unknown);
        };
        let reply = exchange(
            transport,
            switch_activation_setup(vendor_interface),
            activation,
        )?;
        if !reply
            .is_some_and(|bytes| valid_switch_activation_reply(self.activation_sequence, 0, bytes))
        {
            return Ok(Outcome::Unknown);
        }
        let read = ConfigRead {
            item,
            sequence: self.readback_sequence,
        };
        Ok(read
            .read_switch(vendor_interface, transport)?
            .map_or(Outcome::Unknown, Outcome::Observed))
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::solo_control::valid_set_data_reply;
    use audio_proto::CAP_DIRECT_MONITOR;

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
        calls: usize,
        interface: u8,
        change: DirectMonitorChange,
        commands: [Completion<'a>; 3],
    }

    impl<const N: usize> Transport<N> for Recorder<'_> {
        type Error = u8;

        fn send(&mut self, setup: [u8; 8], frame: &[u8; N]) -> Result<usize, u8> {
            let command = self.calls / 3;
            let (opcode, payload, sequence, argument, length) = match command {
                0 => (1, 9, self.change.upload_sequence, 7, 25),
                1 => (2, 4, self.change.activation_sequence, 4, 20),
                _ => (0, 8, self.change.readback_sequence, 7, 24),
            };
            kani::assert(
                self.calls % 3 == 0 && command < 3,
                "one OUT per stage in order",
            );
            let [lo, hi] = sequence.to_le_bytes();
            kani::assert(
                N == usize::from(length)
                    && setup == [0x21, 2, 0, 0, self.interface, 0, length, 0]
                    && frame[..16]
                        == [
                            opcode, 0, 128, 0, payload, 0, lo, hi, 0, 0, 0, 0, 0, 0, 0, 0,
                        ]
                    && frame[16..20] == [argument, 0, 0, 0],
                "send only the Direct Monitor upload, activation and read",
            );
            if command != 1 {
                kani::assert(
                    frame[20..24] == [1, 0, 0, 0],
                    "transfer one configuration byte",
                );
            }
            if command == 0 {
                kani::assert(
                    frame[24] == u8::from(self.change.enabled),
                    "upload the requested boolean",
                );
            }
            self.calls += 1;
            self.commands[command].sent
        }

        fn wait_for_ack(&mut self) -> Result<(), u8> {
            let command = self.calls / 3;
            kani::assert(
                self.calls % 3 == 1 && command < 3,
                "wait once for each command",
            );
            self.calls += 1;
            self.commands[command].ack
        }

        fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], u8> {
            let command = self.calls / 3;
            let length = if command == 2 { 17 } else { 16 };
            kani::assert(
                self.calls % 3 == 2
                    && command < 3
                    && setup == [0xa1, 3, 0, 0, self.interface, 0, length, 0],
                "receive the expected reply for each command after its ACK",
            );
            self.calls += 1;
            self.commands[command].reply
        }
    }

    fn expected(io: &Recorder<'_>, mask: u64) -> (usize, Result<Outcome, u8>) {
        if mask & CAP_DIRECT_MONITOR == 0 {
            return (0, Ok(Outcome::Unsupported));
        }
        for (command, len) in [25, 20, 24].into_iter().enumerate() {
            let step = io.commands[command];
            let start = 3 * command;
            match step.sent {
                Err(error) => return (start + 1, Err(error)),
                Ok(n) if n != len => return (start + 1, Ok(Outcome::Unknown)),
                Ok(_) => {}
            }
            if let Err(error) = step.ack {
                return (start + 2, Err(error));
            }
            let reply = match step.reply {
                Err(error) => return (start + 3, Err(error)),
                Ok(reply) => reply,
            };
            let valid = match command {
                0 => valid_set_data_reply(io.change.upload_sequence, 0, reply),
                1 => valid_switch_activation_reply(io.change.activation_sequence, 0, reply),
                _ => {
                    let read = ConfigRead {
                        item: ConfigItem::DirectMonitor,
                        sequence: io.change.readback_sequence,
                    };
                    return (
                        9,
                        Ok(read
                            .decode_switch(0, reply)
                            .map_or(Outcome::Unknown, Outcome::Observed)),
                    );
                }
            };
            if !valid {
                return (start + 3, Ok(Outcome::Unknown));
            }
        }
        unreachable!()
    }

    #[kani::proof]
    #[kani::unwind(26)]
    fn direct_monitor_requires_capability_and_independent_readback() {
        let mask: u64 = kani::any();
        let mut io = Recorder {
            calls: 0,
            interface: kani::any(),
            change: kani::any(),
            commands: [
                Completion::symbolic(),
                Completion::symbolic(),
                Completion::symbolic(),
            ],
        };
        let (calls, result) = expected(&io, mask);
        let actual = io.change.apply(DeviceCaps(mask), io.interface, &mut io);
        kani::assert(
            io.calls == calls && actual == result,
            "exact transfer count and first failure or independent observation",
        );
        kani::cover!(mask == !CAP_DIRECT_MONITOR && io.calls == 0);
        kani::cover!(io.calls == 6 && actual == Ok(Outcome::Unknown));
        kani::cover!(io.calls == 9 && actual.is_err());
        kani::cover!(actual == Ok(Outcome::Observed(!io.change.enabled)));
        kani::cover!(actual == Ok(Outcome::Observed(io.change.enabled)));
    }
}

//! Changes to the Solo's reversible configuration switches.

use crate::solo_control::vendor_ep0::{
    ReadCommand, config_byte_write_setup, switch_activation_setup,
};
use crate::solo_control::{ConfigItem, ConfigRead, valid_switch_activation_reply};
use crate::vendor_exchange::{Transport, exchange};
use audio_proto::{Capability, DeviceCaps};

/// What a reversible switch change established.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    /// The established mask lacks the switch's capability. No transfer was issued.
    Unsupported,
    /// An incomplete or invalid exchange supplied no switch observation.
    Unknown,
    /// State observed by readback, which may differ from the requested state.
    Observed(bool),
}

/// Solo switches that occupy bit zero of a shared configuration byte.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum PackedSwitch {
    /// Air on input 1.
    Air,
    /// Instrument rather than line level on input 2.
    InputLevel,
}

/// A bit change and the four sequences allocated by the serialized transport.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct PackedSwitchChange {
    /// Switch to change.
    pub switch: PackedSwitch,
    /// Desired value of bit zero.
    pub enabled: bool,
    /// Sequence for reading the current raw register byte.
    pub prior_sequence: u16,
    /// Sequence for uploading the modified byte.
    pub upload_sequence: u16,
    /// Sequence for activating the changed register.
    pub activation_sequence: u16,
    /// Sequence for independently observing the switch after activation.
    pub readback_sequence: u16,
}

impl PackedSwitchChange {
    /// Read, update, activate and observe one supported switch. Supply this
    /// attachment's established capability mask and resolved vendor interface.
    /// The caller serializes the whole operation against other register changes.
    /// An incomplete change may already have affected the hardware.
    ///
    /// # Errors
    /// Returns the first transport error without retry or rollback.
    pub fn apply<T, E>(
        self,
        caps: DeviceCaps,
        vendor_interface: u8,
        transport: &mut T,
    ) -> Result<Outcome, E>
    where
        T: Transport<24, Error = E> + Transport<25, Error = E> + Transport<20, Error = E>,
    {
        let (item, capability) = match self.switch {
            PackedSwitch::Air => (ConfigItem::Air, Capability::MicAir),
            PackedSwitch::InputLevel => (ConfigItem::InputLevel, Capability::InstHiZ),
        };
        if !caps.supports(capability) {
            return Ok(Outcome::Unsupported);
        }
        let prior = ConfigRead {
            item,
            sequence: self.prior_sequence,
        };
        let setup = ReadCommand::ConfigByte.setup(vendor_interface);
        let Some(reply) = exchange(transport, setup, prior.encode())? else {
            return Ok(Outcome::Unknown);
        };
        let Some(upload) =
            prior.encode_packed_switch_write(0, reply, self.upload_sequence, self.enabled)
        else {
            return Ok(Outcome::Unknown);
        };
        let readback = ConfigRead {
            item,
            sequence: self.readback_sequence,
        };
        upload_activate_readback(
            transport,
            vendor_interface,
            upload,
            self.upload_sequence,
            self.activation_sequence,
            readback,
        )
    }
}

pub(crate) fn upload_activate_readback<T, E>(
    transport: &mut T,
    vendor_interface: u8,
    upload: [u8; 25],
    upload_sequence: u16,
    activation_sequence: u16,
    readback: ConfigRead,
) -> Result<Outcome, E>
where
    T: Transport<25, Error = E> + Transport<20, Error = E> + Transport<24, Error = E>,
{
    let Some(reply) = exchange(transport, config_byte_write_setup(vendor_interface), upload)?
    else {
        return Ok(Outcome::Unknown);
    };
    let Some(activation) =
        readback
            .item
            .encode_switch_activation(upload_sequence, 0, reply, activation_sequence)
    else {
        return Ok(Outcome::Unknown);
    };
    let reply = exchange(
        transport,
        switch_activation_setup(vendor_interface),
        activation,
    )?;
    if !reply.is_some_and(|bytes| valid_switch_activation_reply(activation_sequence, 0, bytes)) {
        return Ok(Outcome::Unknown);
    }
    Ok(readback
        .read_switch(vendor_interface, transport)?
        .map_or(Outcome::Unknown, Outcome::Observed))
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::solo_control::valid_set_data_reply;
    use audio_proto::{CAP_INST_HIZ, CAP_MIC_AIR};

    struct Recorder {
        change: PackedSwitchChange,
        interface: u8,
        item: ConfigItem,
        register: u8,
        activation: u8,
        prior_byte: Option<u8>,
        calls: usize,
        // Set at the first event that requires the operation to return.
        terminal: Option<Result<Outcome, u8>>,
    }

    impl Recorder {
        fn next(&mut self, stage: usize) -> usize {
            kani::assert(
                self.terminal.is_none(),
                "no transfers after refusal, failure or observation",
            );
            kani::assert(
                self.calls < 12 && self.calls % 3 == stage,
                "exact OUT, ACK, IN order",
            );
            let command = self.calls / 3;
            self.calls += 1;
            command
        }
    }

    impl<const N: usize> Transport<N> for Recorder {
        type Error = u8;

        fn send(&mut self, setup: [u8; 8], frame: &[u8; N]) -> Result<usize, u8> {
            let command = self.next(0);
            let (opcode, size, sequence, argument, length) = match command {
                0 => (0, 8, self.change.prior_sequence, self.register, 24),
                1 => (1, 9, self.change.upload_sequence, self.register, 25),
                2 => (2, 4, self.change.activation_sequence, self.activation, 20),
                _ => (0, 8, self.change.readback_sequence, self.register, 24),
            };
            let [lo, hi] = sequence.to_le_bytes();
            kani::assert(
                N == usize::from(length)
                    && setup == [0x21, 2, 0, 0, self.interface, 0, length, 0]
                    && frame[..16] == [opcode, 0, 128, 0, size, 0, lo, hi, 0, 0, 0, 0, 0, 0, 0, 0]
                    && frame[16..20] == [argument, 0, 0, 0],
                "address the selected packed switch and sequence throughout",
            );
            if command != 2 {
                kani::assert(frame[20..24] == [1, 0, 0, 0], "transfer one register byte");
            }
            if command == 1 {
                let expected = self.prior_byte.unwrap() / 2 * 2 + u8::from(self.change.enabled);
                kani::assert(
                    frame[24] == expected,
                    "upload preserves all seven neighboring bits",
                );
            }
            let sent = kani::any();
            self.terminal = match sent {
                Err(error) => Some(Err(error)),
                Ok(n) if n != N => Some(Ok(Outcome::Unknown)),
                Ok(_) => None,
            };
            sent
        }

        fn wait_for_ack(&mut self) -> Result<(), u8> {
            self.next(1);
            let ack: Result<(), u8> = kani::any();
            self.terminal = ack.err().map(Err);
            ack
        }

        fn receive(&mut self, setup: [u8; 8]) -> Result<&[u8], u8> {
            let command = self.next(2);
            let length = [17, 16, 16, 17][command];
            kani::assert(
                setup == [0xa1, 3, 0, 0, self.interface, 0, length, 0],
                "exact reply setup",
            );
            if kani::any() {
                let error: u8 = kani::any();
                self.terminal = Some(Err(error));
                return Err(error);
            }
            let reply = kani::arbitrary::any_slice_ref_unbounded::<u8>();
            let valid = match command {
                0 => {
                    let read = ConfigRead {
                        item: self.item,
                        sequence: self.change.prior_sequence,
                    };
                    self.prior_byte = read.decode_reply(reply);
                    self.prior_byte.is_some()
                }
                1 => valid_set_data_reply(self.change.upload_sequence, 0, reply),
                2 => valid_switch_activation_reply(self.change.activation_sequence, 0, reply),
                _ => {
                    let read = ConfigRead {
                        item: self.item,
                        sequence: self.change.readback_sequence,
                    };
                    let observed = read
                        .decode_reply(reply)
                        .map(|byte| Outcome::Observed(byte & 1 != 0));
                    self.terminal = Some(Ok(observed.unwrap_or(Outcome::Unknown)));
                    return Ok(reply);
                }
            };
            if !valid {
                self.terminal = Some(Ok(Outcome::Unknown));
            }
            Ok(reply)
        }
    }

    #[kani::proof]
    #[kani::unwind(26)]
    fn packed_switch_uses_its_own_capability_register_and_readback() {
        let change: PackedSwitchChange = kani::any();
        let mask: u64 = kani::any();
        let (cap, item, register, activation) = match change.switch {
            PackedSwitch::Air => (CAP_MIC_AIR, ConfigItem::Air, 9, 8),
            PackedSwitch::InputLevel => (CAP_INST_HIZ, ConfigItem::InputLevel, 8, 7),
        };
        let mut io = Recorder {
            change,
            interface: kani::any(),
            item,
            register,
            activation,
            prior_byte: None,
            calls: 0,
            terminal: (mask & cap == 0).then_some(Ok(Outcome::Unsupported)),
        };
        let actual = change.apply(DeviceCaps(mask), io.interface, &mut io);
        kani::assert(
            io.terminal == Some(actual),
            "return the first error, unknown, unsupported, or observed bit",
        );
        kani::cover!(mask == !cap && io.calls == 0);
        kani::cover!(io.calls == 3 && io.prior_byte.is_none() && actual == Ok(Outcome::Unknown));
        kani::cover!(
            register == 9
                && io.prior_byte == Some(0xfe)
                && change.enabled
                && actual == Ok(Outcome::Observed(false))
        );
        kani::cover!(
            register == 8
                && io.prior_byte == Some(0xff)
                && !change.enabled
                && actual == Ok(Outcome::Observed(true))
        );
        kani::cover!(io.calls == 12 && actual.is_err());
    }
}

//! EP0 setup packets for Solo vendor initialization and configuration transfers.

#[cfg(creusot)]
use creusot_std::prelude::{ensures, logic};

/// Request the 24 unframed bytes that precede notification setup and `INIT_1`.
/// Supply the vendor interface number from the same Solo attachment.
#[must_use]
#[cfg_attr(creusot, ensures(result[0] == 161u8 && result[1] == 0u8 &&
    result[2] == 0u8 && result[3] == 0u8 && result[4] == vendor_interface &&
    result[5] == 0u8 && result[6] == 24u8 && result[7] == 0u8))]
pub fn initial_read_setup(vendor_interface: u8) -> [u8; 8] {
    [0xa1, 0, 0, 0, vendor_interface, 0, 24, 0]
}

/// Framed commands used for initialization and reading one configuration byte.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum ReadCommand {
    /// Send [`super::INIT_1_REQUEST`]; expect an empty reply payload.
    Init1,
    /// Send [`super::INIT_2_REQUEST`]; expect the firmware reply payload.
    Init2,
    /// Send a [`super::ConfigRead`]; expect one configuration byte.
    ConfigByte,
}

/// Control setup packets for the two transfers of one framed command.
#[derive(Clone, Copy, Debug)]
pub struct CommandSetup {
    /// OUT transfer carrying the complete framed request.
    pub send: [u8; 8],
    /// IN transfer for the framed response, issued after the command ACK.
    pub receive: [u8; 8],
}

#[cfg(creusot)]
#[logic(open(self))]
fn setup_fields(wire: [u8; 8], kind: u8, request: u8, interface: u8, length: u8) -> bool {
    pearlite! {
        wire[0] == kind && wire[1] == request && wire[2] == 0u8 && wire[3] == 0u8 &&
        wire[4] == interface && wire[5] == 0u8 && wire[6] == length && wire[7] == 0u8
    }
}

/// Address the framed one-byte `SET_DATA` request and its empty-payload reply.
/// Send the prepared 25-byte frame on the resolved vendor interface. After
/// the complete OUT transfer and its interrupt ACK, receive the 16-byte header
/// and check it with [`super::valid_set_data_reply`].
#[must_use]
#[cfg_attr(creusot, ensures(setup_fields(result.send, 33u8, 2u8, vendor_interface, 25u8) &&
    setup_fields(result.receive, 161u8, 3u8, vendor_interface, 16u8)))]
pub fn config_byte_write_setup(vendor_interface: u8) -> CommandSetup {
    framed_setup(vendor_interface, 25, 16)
}

/// Address the 20-byte switch activation and its 16-byte framed reply to the
/// resolved vendor interface. Complete the OUT and await its interrupt ACK
/// before issuing the IN; the ACK is not the activation reply.
#[must_use]
#[cfg_attr(creusot, ensures(setup_fields(result.send, 33u8, 2u8, vendor_interface, 20u8) &&
    setup_fields(result.receive, 161u8, 3u8, vendor_interface, 16u8)))]
pub fn switch_activation_setup(vendor_interface: u8) -> CommandSetup {
    framed_setup(vendor_interface, 20, 16)
}

#[cfg_attr(creusot, ensures(setup_fields(result.send, 33u8, 2u8, interface, send_length) &&
    setup_fields(result.receive, 161u8, 3u8, interface, reply_length)))]
fn framed_setup(interface: u8, send_length: u8, reply_length: u8) -> CommandSetup {
    CommandSetup {
        send: [0x21, 2, 0, 0, interface, 0, send_length, 0],
        receive: [0xa1, 3, 0, 0, interface, 0, reply_length, 0],
    }
}

impl ReadCommand {
    /// Address both transfers to the same resolved vendor interface. The
    /// lengths include the 16-byte message header. The caller must complete
    /// the OUT transfer, wait for the pending command's ACK, and pass only
    /// the bytes actually received to the matching reply decoder.
    #[must_use]
    #[cfg_attr(creusot, ensures(result.send[0] == 33u8 && result.send[1] == 2u8 &&
        result.receive[0] == 161u8 && result.receive[1] == 3u8))]
    #[cfg_attr(creusot, ensures(result.send[4] == vendor_interface && result.receive[4] == vendor_interface &&
        (forall<i> i == 2 || i == 3 || i == 5 || i == 7 ==>
            result.send[i] == 0u8 && result.receive[i] == 0u8)))]
    #[cfg_attr(creusot, ensures(match self {
        Self::Init1 => result.send[6] == 16u8 && result.receive[6] == 16u8,
        Self::Init2 => result.send[6] == 16u8 && result.receive[6] == 100u8,
        Self::ConfigByte => result.send[6] == 24u8 && result.receive[6] == 17u8,
    }))]
    pub fn setup(self, vendor_interface: u8) -> CommandSetup {
        let (send_length, reply_length) = match self {
            Self::Init1 => (16, 16),
            Self::Init2 => (16, 100),
            Self::ConfigByte => (24, 17),
        };
        framed_setup(vendor_interface, send_length, reply_length)
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    fn fields(wire: [u8; 8]) -> (u8, u8, u16, u16, u16) {
        let value = u16::from_le_bytes([wire[2], wire[3]]);
        let index = u16::from_le_bytes([wire[4], wire[5]]);
        let length = u16::from_le_bytes([wire[6], wire[7]]);
        (wire[0], wire[1], value, index, length)
    }

    #[kani::proof]
    fn switch_activation_addresses_both_stages_to_the_vendor_interface() {
        let interface: u8 = kani::any();
        let setup = switch_activation_setup(interface);
        let index = u16::from(interface);
        kani::assert(
            fields(setup.send) == (0x21, 2, 0, index, 20)
                && fields(setup.receive) == (0xa1, 3, 0, index, 16),
            "activation uses the resolved interface for its 20-byte request and 16-byte reply",
        );
        kani::cover!(interface == u8::MAX);
    }

    #[kani::proof]
    fn byte_upload_addresses_both_stages_to_the_vendor_interface() {
        let interface: u8 = kani::any();
        let setup = config_byte_write_setup(interface);
        let index = u16::from(interface);
        kani::assert(
            fields(setup.send) == (0x21, 2, 0, index, 25)
                && fields(setup.receive) == (0xa1, 3, 0, index, 16),
            "SET_DATA sends 25 bytes and receives the header on the same interface",
        );
        kani::cover!(interface == u8::MAX);
    }

    #[kani::proof]
    fn initial_read_is_an_unframed_interface_request() {
        let interface: u8 = kani::any();
        let setup = initial_read_setup(interface);
        kani::assert(
            fields(setup) == (0xa1, 0, 0, u16::from(interface), 24),
            "initial class/interface IN requests 24 unframed bytes",
        );
        kani::cover!(interface == 3 && setup[6] == 24);
    }

    #[kani::proof]
    fn framed_transfers_preserve_target_and_include_both_headers() {
        let command: ReadCommand = kani::any();
        let interface: u8 = kani::any();
        let setup = command.setup(interface);
        let (request_payload, reply_payload) = match command {
            ReadCommand::Init1 => (0, 0),
            ReadCommand::Init2 => (0, 84),
            ReadCommand::ConfigByte => (8, 1),
        };
        let index = u16::from(interface);
        kani::assert(
            fields(setup.send) == (0x21, 2, 0, index, 16 + request_payload),
            "class/interface OUT sends exactly the command frame",
        );
        kani::assert(
            fields(setup.receive) == (0xa1, 3, 0, index, 16 + reply_payload),
            "class/interface IN requests the entire matching reply frame",
        );
        kani::cover!(setup.send[6] == setup.receive[6]);
        kani::cover!(setup.receive[6] == 100 && interface == 3);
        kani::cover!(setup.send[6] == 24 && interface == u8::MAX);
    }
}

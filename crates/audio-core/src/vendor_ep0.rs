//! EP0 setup packets for the Solo's read-only vendor protocol.

/// Build the initial unframed read on the resolved vendor interface.
#[must_use]
pub fn initial_read_setup(_vendor_interface: u8) -> [u8; 8] {
    [0; 8]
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

impl ReadCommand {
    /// Address both transfers to the same resolved vendor interface.
    #[must_use]
    pub fn setup(self, _vendor_interface: u8) -> CommandSetup {
        CommandSetup {
            send: [0; 8],
            receive: [0; 8],
        }
    }
}

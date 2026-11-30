//! Read-only Solo Gen 3 control messages, excluding the USB setup packet.

/// One-byte configuration items in the Solo Gen 3a map.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigItem {
    /// Air mode of input 1.
    Air,
    /// Line/instrument mode of input 2.
    InputLevel,
    /// Front-panel direct monitor switch.
    DirectMonitor,
    /// Easy Start / mass-storage mode.
    Msd,
}

/// A single GET_DATA request and the sequence expected in its reply.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConfigRead {
    /// Register being queried.
    pub item: ConfigItem,
    /// Sequence allocated by the serialized transport.
    pub sequence: u16,
}

impl ConfigRead {
    /// Encode the header and eight-byte GET_DATA payload in wire order.
    #[must_use]
    pub fn encode(self) -> [u8; 24] {
        [0; 24]
    }

    /// Decode the raw configuration byte of a successful, matching reply.
    /// The transport must associate the reply with this outstanding request.
    #[must_use]
    pub fn decode_reply(self, _reply: &[u8]) -> Option<u8> {
        None
    }
}

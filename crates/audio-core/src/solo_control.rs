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

/// A single `GET_DATA` request and the sequence expected in its reply.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConfigRead {
    /// Register being queried.
    pub item: ConfigItem,
    /// Sequence allocated by the serialized transport.
    pub sequence: u16,
}

impl ConfigRead {
    fn header(self, payload_length: u8) -> [u8; 16] {
        let mut header = [0; 16];
        header[..4].copy_from_slice(&0x0080_0000_u32.to_le_bytes());
        header[4] = payload_length;
        header[6..8].copy_from_slice(&self.sequence.to_le_bytes());
        header
    }

    /// Encode the header and eight-byte `GET_DATA` payload in wire order.
    #[must_use]
    pub fn encode(self) -> [u8; 24] {
        let mut message = [0; 24];
        message[..16].copy_from_slice(&self.header(8));
        // Payload: little-endian u32 register offset followed by u32 read count.
        message[16] = match self.item {
            ConfigItem::Air => 0x09,
            ConfigItem::InputLevel => 0x08,
            ConfigItem::DirectMonitor => 0x07,
            ConfigItem::Msd => 0x04,
        };
        message[20] = 1;
        message
    }

    /// Decode the raw configuration byte of a successful, matching reply.
    /// The transport must associate the reply with this outstanding request.
    #[must_use]
    pub fn decode_reply(self, reply: &[u8]) -> Option<u8> {
        let (value, header) = reply.split_last()?;
        (header == self.header(1)).then_some(*value)
    }
}

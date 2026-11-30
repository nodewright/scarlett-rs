//! Read-only Solo Gen 3 control messages, excluding the USB setup packet.

#[cfg(creusot)]
use creusot_std::prelude::{DeepModel, ensures};

/// One-byte configuration items in the Solo Gen 3a map.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(creusot, derive(DeepModel))]
#[cfg_attr(kani, derive(kani::Arbitrary))]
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
#[cfg_attr(creusot, derive(DeepModel))]
pub struct ConfigRead {
    /// Register being queried.
    pub item: ConfigItem,
    /// Sequence allocated by the serialized transport.
    pub sequence: u16,
}

impl ConfigRead {
    #[cfg_attr(creusot, ensures(result[6]@ + 256 * result[7]@ == self.sequence@))]
    fn header(self, payload_length: u8) -> [u8; 16] {
        let mut header = [0; 16];
        // GET_DATA = 0x0080_0000, little endian; error and pad stay zero.
        header[2] = 0x80;
        header[4] = payload_length;
        // Both digits of a base-256 u16 fit exactly in one byte.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "remainder modulo 256 is at most 255"
        )]
        let low = (self.sequence % 256) as u8;
        header[6] = low;
        header[7] = (self.sequence / 256) as u8;
        header
    }

    /// Encode the header and eight-byte `GET_DATA` payload in wire order.
    #[cfg_attr(creusot, ensures(result[6]@ + 256 * result[7]@ == self.sequence@))]
    #[cfg_attr(creusot, ensures(result[16] == match self.item {
        ConfigItem::Air => 9u8, ConfigItem::InputLevel => 8u8,
        ConfigItem::DirectMonitor => 7u8, ConfigItem::Msd => 4u8,
    }))]
    #[must_use]
    pub fn encode(self) -> [u8; 24] {
        let mut message = [0; 24];
        let (header, _) = message.split_at_mut(16);
        header.copy_from_slice(&self.header(8));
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

#[cfg(kani)]
mod proofs {
    use super::{ConfigItem, ConfigRead};

    #[kani::proof]
    #[kani::unwind(25)]
    fn config_read_request_encodes_exact_fields() {
        let item: ConfigItem = kani::any();
        let sequence: u16 = kani::any();
        let bytes = ConfigRead { item, sequence }.encode();
        let offset = match item {
            ConfigItem::Msd => 4,
            ConfigItem::DirectMonitor => 7,
            ConfigItem::InputLevel => 8,
            ConfigItem::Air => 9,
        };
        kani::assert(bytes[..4] == [0, 0, 128, 0], "only GET_DATA is emitted");
        kani::assert(bytes[4..6] == [8, 0], "exact request payload size");
        kani::assert(
            u16::from_le_bytes([bytes[6], bytes[7]]) == sequence,
            "sequence round-trips",
        );
        kani::assert(bytes[8..16] == [0; 8], "zero status and reserved words");
        kani::assert(
            bytes[16..20] == [offset, 0, 0, 0],
            "read the selected register",
        );
        kani::assert(bytes[20..] == [1, 0, 0, 0], "request exactly one byte");
        kani::cover!(sequence == u16::MAX && matches!(item, ConfigItem::Msd));
    }

    #[kani::proof]
    #[kani::unwind(18)]
    fn config_read_reply_requires_exact_header() {
        let bytes: [u8; 18] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        let read = ConfigRead {
            item: kani::any(),
            sequence: kani::any(),
        };
        let result = read.decode_reply(&bytes[..len]);
        let valid = len == 17
            && bytes[..6] == [0, 0, 128, 0, 1, 0]
            && u16::from_le_bytes([bytes[6], bytes[7]]) == read.sequence
            && bytes[8..16] == [0; 8];
        kani::assert(
            result == valid.then_some(bytes[16]),
            "return data iff the complete reply matches",
        );
        kani::cover!(result == Some(255));
        kani::cover!(len == 17 && read.sequence == 1 && bytes[6..8] == [0, 0] && result.is_none());
    }
}

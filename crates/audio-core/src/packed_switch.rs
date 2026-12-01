use super::{ConfigItem, ConfigRead, config_header};
#[cfg(creusot)]
use creusot_std::prelude::{bitwise_proof, ensures};

#[cfg_attr(creusot, bitwise_proof)]
#[cfg_attr(creusot, ensures((result & 254u8) == (current & 254u8)))]
#[cfg_attr(creusot, ensures(((result & 1u8) != 0u8) == enabled))]
fn set_switch_bit(current: u8, enabled: bool) -> u8 {
    if enabled { current | 1 } else { current & !1 }
}

impl ConfigRead {
    /// Prepare a `SET_DATA` frame for Air or input 2 Line/Inst from the raw
    /// reply to this read, preserving bits 1–7. Pass the USB completion status
    /// and actual reply bytes. The caller must serialize the read and update on
    /// the same register and attachment: the reply does not echo the offset.
    /// This frame excludes EP0 setup, activation and subsequent readback.
    #[must_use]
    #[cfg_attr(creusot, ensures((result != None) == (
        (match self.item { ConfigItem::Air | ConfigItem::InputLevel => true, _ => false }) &&
        completion_status == 0i32 && reply@.len() == 17 &&
        reply[0] == 0u8 && reply[1] == 0u8 && reply[2] == 128u8 && reply[3] == 0u8 &&
        reply[4] == 1u8 && reply[5] == 0u8 && reply[6]@ + 256 * reply[7]@ == self.sequence@ &&
        (forall<i> 8 <= i && i < 16 ==> reply[i] == 0u8)
    )))]
    #[cfg_attr(creusot, ensures(match result {
        Some(wire) => wire[0] == 1u8 && wire[1] == 0u8 && wire[2] == 128u8 && wire[3] == 0u8 &&
            wire[4] == 9u8 && wire[5] == 0u8 && wire[6]@ + 256 * wire[7]@ == write_sequence@ &&
            (forall<i> 8 <= i && i < 16 ==> wire[i] == 0u8) &&
            wire[16] == (match self.item { ConfigItem::Air => 9u8, _ => 8u8 }) &&
            wire[20] == 1u8 && (forall<i> 17 <= i && i < 24 && i != 20 ==> wire[i] == 0u8) &&
            reply@.len() == 17 && (wire[24] & 254u8) == (reply[16] & 254u8) &&
            ((wire[24] & 1u8) != 0u8) == enabled,
        None => true,
    }))]
    pub fn encode_packed_switch_write(
        self,
        completion_status: i32,
        reply: &[u8],
        write_sequence: u16,
        enabled: bool,
    ) -> Option<[u8; 25]> {
        if completion_status != 0 || !matches!(self.item, ConfigItem::Air | ConfigItem::InputLevel)
        {
            return None;
        }
        let current = self.decode_reply(reply)?;
        let mut frame = [0; 25];
        let (header, _) = frame.split_at_mut(16);
        header.copy_from_slice(&config_header(1, write_sequence, 9));
        frame[16] = self.item.offset();
        frame[20] = 1;
        frame[24] = set_switch_bit(current, enabled);
        Some(frame)
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(26)] // header and complete fixed-size frame comparisons
    fn packed_switch_write_requires_readback_and_preserves_neighbors() {
        let read = ConfigRead {
            item: kani::any(),
            sequence: kani::any(),
        };
        let status: i32 = kani::any();
        let reply = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let sequence: u16 = kani::any();
        let enabled: bool = kani::any();
        let result = read.encode_packed_switch_write(status, reply, sequence, enabled);

        let [lo, hi] = read.sequence.to_le_bytes();
        let header = [0, 0, 128, 0, 1, 0, lo, hi, 0, 0, 0, 0, 0, 0, 0, 0];
        let offset = match read.item {
            ConfigItem::Air => Some(9),
            ConfigItem::InputLevel => Some(8),
            ConfigItem::DirectMonitor | ConfigItem::Msd => None,
        };
        let matching = status == 0 && reply.len() == 17 && reply[..16] == header;
        kani::assert(
            result.is_some() == (matching && offset.is_some()),
            "only a successful matched packed switch read can supply the prior byte",
        );
        if let Some(frame) = result {
            let [low, high] = sequence.to_le_bytes();
            let value = reply[16] / 2 * 2 + u8::from(enabled);
            let register = offset.unwrap();
            let expected = [
                1, 0, 128, 0, 9, 0, low, high, 0, 0, 0, 0, 0, 0, 0, 0, register, 0, 0, 0, 1, 0, 0,
                0, value,
            ];
            kani::assert(
                frame == expected,
                "exact SET_DATA frame and preserved neighboring bits",
            );
            kani::cover!(
                enabled && reply[16] == 0xfe && sequence == 0 && read.sequence == u16::MAX
            );
            kani::cover!(
                !enabled && reply[16] == 0xff && matches!(read.item, ConfigItem::InputLevel)
            );
        }
        kani::cover!(matching && matches!(read.item, ConfigItem::Msd) && result.is_none());
    }
}

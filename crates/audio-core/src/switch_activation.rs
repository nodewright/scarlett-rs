use super::{ConfigItem, config_header, valid_set_data_reply};
#[cfg(creusot)]
use creusot_std::prelude::*;

#[cfg(creusot)]
#[logic(open(self))]
fn empty_reply(bytes: Seq<u8>, command_low: u8, sequence: u16) -> bool {
    pearlite! {
        bytes.len() == 16 && bytes[0] == command_low && bytes[1] == 0u8 &&
        bytes[2] == 128u8 && bytes[3] == 0u8 && bytes[4] == 0u8 && bytes[5] == 0u8 &&
        bytes[6]@ + 256 * bytes[7]@ == sequence@ &&
        (forall<i> 8 <= i && i < 16 ==> bytes[i] == 0u8)
    }
}

impl ConfigItem {
    /// Prepare `DATA_CMD` for Air, input 2 Line/Inst, or Direct Monitor after a
    /// successful `SET_DATA` reply. The caller must track which item was uploaded
    /// and serialize both commands on the same attachment: the upload reply
    /// does not identify a register. The activation has its own sequence.
    /// MSD and the NVRAM save command are outside this operation.
    #[must_use]
    #[cfg_attr(creusot, ensures((result != None) == (
        (match self { ConfigItem::Msd => false, _ => true }) && upload_status == 0i32 &&
        empty_reply(upload_reply@, 1u8, upload_sequence))))]
    #[cfg_attr(creusot, ensures(match result {
        Some(wire) => wire[0] == 2u8 && wire[1] == 0u8 && wire[2] == 128u8 && wire[3] == 0u8 &&
            wire[4] == 4u8 && wire[5] == 0u8 && wire[6]@ + 256 * wire[7]@ == activation_sequence@ &&
            (forall<i> 8 <= i && i < 16 ==> wire[i] == 0u8) &&
            (match self { ConfigItem::Air => wire[16] == 8u8, ConfigItem::InputLevel => wire[16] == 7u8,
                ConfigItem::DirectMonitor => wire[16] == 4u8, ConfigItem::Msd => false }) &&
            wire[17] == 0u8 && wire[18] == 0u8 && wire[19] == 0u8,
        None => true,
    }))]
    pub fn encode_switch_activation(
        self,
        upload_sequence: u16,
        upload_status: i32,
        upload_reply: &[u8],
        activation_sequence: u16,
    ) -> Option<[u8; 20]> {
        let code = match self {
            Self::Air => 8,
            Self::InputLevel => 7,
            Self::DirectMonitor => 4,
            Self::Msd => return None,
        };
        if !valid_set_data_reply(upload_sequence, upload_status, upload_reply) {
            return None;
        }
        let mut frame = [0; 20];
        let (header, _) = frame.split_at_mut(16);
        header.copy_from_slice(&config_header(2, activation_sequence, 4));
        frame[16] = code;
        Some(frame)
    }
}

/// Check the framed `DATA_CMD` reply for the pending activation. Pass the USB
/// completion status and actual IN bytes. The reply does not echo the activation
/// code or the switch state; use a separate configuration read for observation.
#[must_use]
#[cfg_attr(creusot, ensures(result == (status == 0i32 && empty_reply(reply@, 2u8, sequence))))]
pub fn valid_switch_activation_reply(sequence: u16, status: i32, reply: &[u8]) -> bool {
    status == 0 && reply == config_header(2, sequence, 0)
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(21)] // compare the fixed 16-byte and 20-byte frames
    fn activation_requires_matched_upload_and_selects_only_switch_codes() {
        let item: ConfigItem = kani::any();
        let upload: u16 = kani::any();
        let activation: u16 = kani::any();
        let status: i32 = kani::any();
        let reply = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let result = item.encode_switch_activation(upload, status, reply, activation);
        let [lo, hi] = upload.to_le_bytes();
        let matched = status == 0 && reply == [1, 0, 128, 0, 0, 0, lo, hi, 0, 0, 0, 0, 0, 0, 0, 0];
        let code = match item {
            ConfigItem::DirectMonitor => Some(4),
            ConfigItem::InputLevel => Some(7),
            ConfigItem::Air => Some(8),
            ConfigItem::Msd => None,
        };
        kani::assert(
            result.is_some() == (matched && code.is_some()),
            "require a matching upload reply and exclude MSD",
        );
        if let Some(frame) = result {
            let [lo, hi] = activation.to_le_bytes();
            let value = code.unwrap();
            let expected = [
                2, 0, 128, 0, 4, 0, lo, hi, 0, 0, 0, 0, 0, 0, 0, 0, value, 0, 0, 0,
            ];
            kani::assert(
                frame == expected,
                "complete activation frame with the item-specific code",
            );
            kani::cover!(upload == u16::MAX && activation == 0);
        }
        kani::cover!(matched && matches!(item, ConfigItem::Msd) && result.is_none());
    }

    #[kani::proof]
    #[kani::unwind(17)] // fixed 16-byte reply
    fn activation_reply_matches_only_complete_successful_data_command() {
        let sequence: u16 = kani::any();
        let status: i32 = kani::any();
        let reply = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let accepted = valid_switch_activation_reply(sequence, status, reply);
        let expected = status == 0
            && reply.len() == 16
            && u32::from_le_bytes([reply[0], reply[1], reply[2], reply[3]]) == 0x0080_0002
            && u16::from_le_bytes([reply[4], reply[5]]) == 0
            && u16::from_le_bytes([reply[6], reply[7]]) == sequence
            && reply[8..] == [0; 8];
        kani::assert(
            accepted == expected,
            "only the matching successful DATA_CMD reply is accepted",
        );
        kani::cover!(accepted && sequence == 0);
        kani::cover!(accepted && sequence == u16::MAX);
    }
}

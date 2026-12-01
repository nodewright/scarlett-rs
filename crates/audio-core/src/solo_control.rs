//! USB control codecs for the Scarlett Solo Gen 3.

use crate::solo_rate::solo_rate_supported;

#[cfg(creusot)]
use creusot_std::prelude::{ensures, logic};

/// Read the sampling-frequency `RANGE` of a resolved, frequency-readable source.
#[derive(Clone, Copy, Debug)]
pub struct ClockRangeRead {
    /// `AudioControl` interface number.
    pub control_interface: u8,
    /// Clock source entity ID on that interface.
    pub clock_source: u8,
}

impl ClockRangeRead {
    #[cfg_attr(creusot, ensures((result == None) == (self.clock_source == 0u8)))]
    #[cfg_attr(creusot, ensures(match result {
        Some(wire) => wire[0] == 161u8 && wire[1] == 2u8 && wire[2] == 0u8 && wire[3] == 1u8 &&
            wire[4] == self.control_interface && wire[5] == self.clock_source &&
            wire[6]@ + 256 * wire[7]@ == length@,
        None => true,
    }))]
    fn request(self, length: u16) -> Option<[u8; 8]> {
        if self.clock_source == 0 {
            return None;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "remainder modulo 256 is at most 255"
        )]
        let low = (length % 256) as u8;
        let high = (length / 256) as u8;
        Some([
            0xa1,
            2,
            0,
            1,
            self.control_interface,
            self.clock_source,
            low,
            high,
        ])
    }

    /// Request just the two-byte `wNumSubRanges` prefix.
    #[must_use]
    #[cfg_attr(creusot, ensures((result == None) == (self.clock_source == 0u8)))]
    #[cfg_attr(creusot, ensures(match result {
        Some(wire) => wire[0] == 161u8 && wire[1] == 2u8 && wire[2] == 0u8 && wire[3] == 1u8 &&
            wire[4] == self.control_interface && wire[5] == self.clock_source && wire[6] == 2u8 && wire[7] == 0u8,
        None => true,
    }))]
    pub fn count_request(self) -> Option<[u8; 8]> {
        self.request(2)
    }

    /// Request the complete table after a successful two-byte count read on
    /// this source and attachment. An empty list needs no follow-up request;
    /// the entire nonempty response must fit in USB's 16-bit `wLength`.
    #[must_use]
    #[cfg_attr(creusot, ensures(if count_reply@.len() == 2 {
        let count = count_reply[0]@ + 256 * count_reply[1]@;
        (result != None) == (self.clock_source != 0u8 && count > 0 && 2 + 12 * count <= 65535)
    } else { result == None }))]
    #[cfg_attr(creusot, ensures(match result {
        Some(wire) => count_reply@.len() == 2 && wire[0] == 161u8 && wire[1] == 2u8 &&
            wire[2] == 0u8 && wire[3] == 1u8 && wire[4] == self.control_interface &&
            wire[5] == self.clock_source &&
            wire[6]@ + 256 * wire[7]@ == 2 + 12 * (count_reply[0]@ + 256 * count_reply[1]@),
        None => true,
    }))]
    pub fn table_request(self, count_reply: &[u8]) -> Option<[u8; 8]> {
        if count_reply.len() != 2 {
            return None;
        }
        let count = u16::from(count_reply[0]) + 256 * u16::from(count_reply[1]);
        if count == 0 || count > (u16::MAX - 2) / 12 {
            return None;
        }
        self.request(2 + 12 * count)
    }
}

/// Build a UAC2 clock-validity `CUR` read. Pass `bmControls` from the
/// resolved source on this interface. No request is available if the source
/// lacks the validity read bit, even if frequency reads are supported.
#[must_use]
#[cfg_attr(creusot, ensures((result != None) == (clock_source != 0u8 && (source_controls & 4u8) != 0u8)))]
#[cfg_attr(creusot, ensures(match result {
    Some(wire) => wire[0] == 161u8 && wire[1] == 1u8 && wire[2] == 0u8 && wire[3] == 2u8 &&
        wire[4] == control_interface && wire[5] == clock_source && wire[6] == 1u8 && wire[7] == 0u8,
    None => true,
}))]
pub fn clock_validity_request(
    control_interface: u8,
    clock_source: u8,
    source_controls: u8,
) -> Option<[u8; 8]> {
    if clock_source == 0 || source_controls & 0x04 == 0 {
        return None;
    }
    Some([0xa1, 1, 0, 2, control_interface, clock_source, 1, 0])
}

/// Decode the single byte received for a successful, matching validity read.
/// Zero reports an invalid clock; nonzero reports valid, as in the stock
/// driver. A transfer with any other length supplies no validity reading.
#[must_use]
#[cfg_attr(creusot, ensures(if reply@.len() == 1 {
    result == Some(reply[0] != 0u8)
} else { result == None }))]
pub fn decode_clock_validity(reply: &[u8]) -> Option<bool> {
    if reply.len() != 1 {
        return None;
    }
    Some(reply[0] != 0)
}

/// Build the UAC2 sampling-frequency `CUR` read setup packet. The caller must
/// resolve the `AudioControl` interface and clock source on this attachment.
/// Entity ID zero does not address a clock source.
#[must_use]
#[cfg_attr(creusot, ensures((result == None) == (clock_source == 0u8)))]
#[cfg_attr(creusot, ensures(match result {
    Some(wire) => wire[0] == 161u8 && wire[1] == 1u8 && wire[2] == 0u8 && wire[3] == 1u8 &&
        wire[4] == control_interface && wire[5] == clock_source && wire[6] == 4u8 && wire[7] == 0u8,
    None => true,
}))]
pub fn clock_frequency_request(control_interface: u8, clock_source: u8) -> Option<[u8; 8]> {
    if clock_source == 0 {
        return None;
    }
    // Class/interface IN, CUR, sampling-frequency selector, target in wIndex, wLength.
    Some([0xa1, 1, 0, 1, control_interface, clock_source, 4, 0])
}

/// Decode a complete sampling-frequency `CUR` data stage into a supported
/// Solo rate in hertz. Pass only bytes received from the pending clock read.
#[must_use]
#[cfg_attr(creusot, ensures(if reply@.len() == 4 {
    let hz = reply[0]@ + 256 * reply[1]@ + 65536 * reply[2]@ + 16777216 * reply[3]@;
    (result != None) == (hz == 44100 || hz == 48000 || hz == 88200 || hz == 96000 ||
        hz == 176400 || hz == 192000)
} else { result == None }))]
#[cfg_attr(creusot, ensures(match result {
    Some(rate) => rate@ == reply[0]@ + 256 * reply[1]@ + 65536 * reply[2]@ + 16777216 * reply[3]@,
    None => true,
}))]
pub fn decode_solo_clock_rate(reply: &[u8]) -> Option<u32> {
    if reply.len() != 4 {
        return None;
    }
    let hz = little_endian_u32([reply[0], reply[1], reply[2], reply[3]]);
    if solo_rate_supported(hz) {
        Some(hz)
    } else {
        None
    }
}

#[cfg_attr(creusot, ensures(result@ == bytes[0]@ + 256 * bytes[1]@ +
    65536 * bytes[2]@ + 16777216 * bytes[3]@))]
fn little_endian_u32(bytes: [u8; 4]) -> u32 {
    u32::from(bytes[0])
        + 0x100 * u32::from(bytes[1])
        + 0x1_0000 * u32::from(bytes[2])
        + 0x100_0000 * u32::from(bytes[3])
}

#[path = "clock_range.rs"]
mod clock_range;
pub use clock_range::solo_clock_range_supports;

#[path = "clock_write.rs"]
mod clock_write;
pub use clock_write::{ClockFrequencyWrite, clock_frequency_write};

#[path = "solo_notification.rs"]
mod notification;
pub use notification::{NotificationMode, SoloNotification};

#[path = "vendor_ep0.rs"]
pub mod vendor_ep0;

#[path = "packed_switch.rs"]
mod packed_switch;

#[path = "switch_activation.rs"]
mod switch_activation;
pub use switch_activation::valid_switch_activation_reply;

/// Solo `INIT_1` message (command 0). Excludes the USB setup packet.
pub const INIT_1_REQUEST: [u8; 16] = [0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// Validate the `INIT_1` response after its interrupt ACK. Pass only the bytes
/// actually received in a successful control read for this outstanding command
/// on the same attachment: a full, all-zero reply is valid.
#[must_use]
#[cfg_attr(creusot, ensures(result == (reply@.len() == 16 && reply[6]@ <= 1 &&
    (forall<i> 0 <= i && i < 16 && i != 6 ==> reply[i] == 0u8))))]
pub fn valid_init_1_reply(reply: &[u8]) -> bool {
    // The normal reply echoes this empty request. With the initialization-only
    // substitution of sequence zero, the entire 16-byte reply is zero.
    reply == INIT_1_REQUEST || reply == [0; 16]
}

/// Solo initialization command 2, sent at sequence 1 after command 0 completes.
/// This message excludes the USB setup packet and has no payload.
pub const INIT_2_REQUEST: [u8; 16] = [2, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// Read the raw firmware version from a complete, successful `INIT_2` reply.
/// Pass the bytes actually received, including the message header. Either the
/// echoed sequence (1) or its initialization-only substitute (0) is accepted.
/// The caller must be waiting for this initialization step on the same attachment.
#[must_use]
#[cfg_attr(creusot, ensures((result != None) == (
    reply@.len() == 100 && reply[0] == 2u8 && reply[1] == 0u8 &&
    reply[2] == 0u8 && reply[3] == 0u8 && reply[4] == 84u8 && reply[5] == 0u8 &&
    reply[6]@ <= 1 && (forall<i> 7 <= i && i < 16 ==> reply[i] == 0u8)
)))]
#[cfg_attr(creusot, ensures(match result {
    Some(version) => version@ == reply[24]@ + 256 * reply[25]@ +
        65536 * reply[26]@ + 16777216 * reply[27]@,
    None => true,
}))]
pub fn decode_init_2_firmware_version(reply: &[u8]) -> Option<u32> {
    if reply.len() != 100 {
        return None;
    }
    // Command 2, 84 payload bytes, sequence 0 or 1, zero status and pad.
    if reply[..6] != [2, 0, 0, 0, 84, 0] || reply[6] > 1 || reply[7..16] != [0; 9] {
        return None;
    }
    // The firmware version is a little-endian u32 at payload offset eight.
    Some(little_endian_u32([
        reply[24], reply[25], reply[26], reply[27],
    ]))
}

/// One-byte configuration items in the Solo Gen 3a map.
#[derive(Clone, Copy, Debug)]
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

impl ConfigItem {
    #[cfg_attr(creusot, ensures(result == match self {
        Self::Air => 9u8, Self::InputLevel => 8u8,
        Self::DirectMonitor => 7u8, Self::Msd => 4u8,
    }))]
    fn offset(self) -> u8 {
        match self {
            Self::Air => 0x09,
            Self::InputLevel => 0x08,
            Self::DirectMonitor => 0x07,
            Self::Msd => 0x04,
        }
    }
}

// GET_DATA (low byte 0), SET_DATA (1), and DATA_CMD (2) share this header.
#[cfg_attr(creusot, ensures(result[6]@ + 256 * result[7]@ == sequence@))]
#[cfg_attr(creusot, ensures(result[0] == command_low && result[1] == 0u8 && result[2] == 128u8 && result[3] == 0u8))]
#[cfg_attr(creusot, ensures(result[4] == payload_length && result[5] == 0u8))]
#[cfg_attr(creusot, ensures(forall<i> 8 <= i && i < 16 ==> result[i] == 0u8))]
fn config_header(command_low: u8, sequence: u16, payload_length: u8) -> [u8; 16] {
    let mut header = [0; 16];
    header[0] = command_low;
    header[2] = 0x80;
    header[4] = payload_length;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "remainder modulo 256 is at most 255"
    )]
    let low = (sequence % 256) as u8;
    header[6] = low;
    header[7] = (sequence / 256) as u8;
    header
}

#[cfg(creusot)]
#[logic(open(self))]
fn byte_write_fields(wire: [u8; 25], sequence: u16, offset: u8, value: u8) -> bool {
    pearlite! {
        wire[0] == 1u8 && wire[1] == 0u8 && wire[2] == 128u8 && wire[3] == 0u8 &&
        wire[4] == 9u8 && wire[5] == 0u8 && wire[6]@ + 256 * wire[7]@ == sequence@ &&
        (forall<i> 8 <= i && i < 16 ==> wire[i] == 0u8) &&
        wire[16] == offset && wire[20] == 1u8 && wire[24] == value &&
        (forall<i> 17 <= i && i < 24 && i != 20 ==> wire[i] == 0u8)
    }
}

#[cfg_attr(creusot, ensures(byte_write_fields(result, sequence, offset, value)))]
fn config_byte_write(sequence: u16, offset: u8, value: u8) -> [u8; 25] {
    let mut frame = [0; 25];
    let (header, _) = frame.split_at_mut(16);
    header.copy_from_slice(&config_header(1, sequence, 9));
    frame[16] = offset;
    frame[20] = 1;
    frame[24] = value;
    frame
}

/// Prepare the Solo's single Direct Monitor switch upload. The switch occupies
/// a whole register byte, so this frame needs no prior read. Use the allocated
/// write sequence for the reply; activation and independent readback are separate.
#[must_use]
#[cfg_attr(creusot, ensures(byte_write_fields(result, write_sequence, 7u8, if enabled { 1u8 } else { 0u8 })))]
pub fn encode_direct_monitor_write(write_sequence: u16, enabled: bool) -> [u8; 25] {
    config_byte_write(
        write_sequence,
        ConfigItem::DirectMonitor.offset(),
        u8::from(enabled),
    )
}

/// Check the framed reply to an outstanding Solo `SET_DATA` upload. Pass the
/// write sequence, USB completion status (zero on success) and actual IN bytes
/// after the pending command's interrupt ACK. A match confirms the upload
/// reply only; it does not establish activation or an observed switch state.
#[must_use]
#[cfg_attr(creusot, ensures(result == (completion_status == 0i32 && reply@.len() == 16 &&
    reply[0] == 1u8 && reply[1] == 0u8 && reply[2] == 128u8 && reply[3] == 0u8 &&
    reply[4] == 0u8 && reply[5] == 0u8 && reply[6]@ + 256 * reply[7]@ == write_sequence@ &&
    (forall<i> 8 <= i && i < 16 ==> reply[i] == 0u8))))]
pub fn valid_set_data_reply(write_sequence: u16, completion_status: i32, reply: &[u8]) -> bool {
    completion_status == 0 && reply == config_header(1, write_sequence, 0)
}

/// A single `GET_DATA` request and the sequence expected in its reply.
#[derive(Clone, Copy, Debug)]
pub struct ConfigRead {
    /// Register being queried.
    pub item: ConfigItem,
    /// Sequence allocated by the serialized transport.
    pub sequence: u16,
}

impl ConfigRead {
    /// Encode the header and eight-byte `GET_DATA` payload in wire order.
    #[cfg_attr(creusot, ensures(result[0] == 0u8 && result[1] == 0u8 && result[2] == 128u8 && result[3] == 0u8))]
    #[cfg_attr(creusot, ensures(result[4] == 8u8 && result[5] == 0u8))]
    #[cfg_attr(creusot, ensures(result[6]@ + 256 * result[7]@ == self.sequence@))]
    #[cfg_attr(creusot, ensures(forall<i> 8 <= i && i < 16 ==> result[i] == 0u8))]
    #[cfg_attr(creusot, ensures(result[16] == match self.item {
        ConfigItem::Air => 9u8, ConfigItem::InputLevel => 8u8,
        ConfigItem::DirectMonitor => 7u8, ConfigItem::Msd => 4u8,
    }))]
    #[cfg_attr(creusot, ensures(result[20] == 1u8 &&
        forall<i> 17 <= i && i < 24 && i != 20 ==> result[i] == 0u8))]
    #[must_use]
    pub fn encode(self) -> [u8; 24] {
        let mut message = [0; 24];
        let (header, _) = message.split_at_mut(16);
        header.copy_from_slice(&config_header(0, self.sequence, 8));
        // Payload: little-endian u32 register offset followed by u32 read count.
        message[16] = self.item.offset();
        message[20] = 1;
        message
    }

    /// Decode the raw configuration byte of a successful, matching reply.
    /// The transport must associate the reply with this outstanding request.
    #[cfg_attr(creusot, ensures((result != None) == (
        reply@.len() == 17 && reply[0] == 0u8 && reply[1] == 0u8 &&
        reply[2] == 128u8 && reply[3] == 0u8 && reply[4] == 1u8 && reply[5] == 0u8 &&
        reply[6]@ + 256 * reply[7]@ == self.sequence@ &&
        (forall<i> 8 <= i && i < 16 ==> reply[i] == 0u8)
    )))]
    #[cfg_attr(creusot, ensures(match result {
        Some(value) => reply@.len() == 17 && reply[16] == value,
        None => true,
    }))]
    #[must_use]
    pub fn decode_reply(self, reply: &[u8]) -> Option<u8> {
        let (value, header) = reply.split_last()?;
        (header == config_header(0, self.sequence, 1)).then_some(*value)
    }

    /// Interpret a completed Solo switch read. `Some(true)` means Air,
    /// instrument level (input 2), Direct Monitor, or MSD is enabled for the
    /// requested item. Pass the USB completion status (zero on success) and
    /// only the bytes received for this outstanding read on this attachment.
    /// `None` supplies no observation, including for an unrecognized full-byte
    /// switch value. Use [`Self::decode_reply`] for raw data on a successful read.
    #[cfg_attr(creusot, ensures((result != None) == (
        completion_status == 0i32 && reply@.len() == 17 &&
        reply[0] == 0u8 && reply[1] == 0u8 && reply[2] == 128u8 && reply[3] == 0u8 &&
        reply[4] == 1u8 && reply[5] == 0u8 && reply[6]@ + 256 * reply[7]@ == self.sequence@ &&
        (forall<i> 8 <= i && i < 16 ==> reply[i] == 0u8) &&
        match self.item {
            ConfigItem::Air | ConfigItem::InputLevel => true,
            ConfigItem::DirectMonitor | ConfigItem::Msd => reply[16] <= 1u8,
        }
    )))]
    #[cfg_attr(creusot, ensures(match result {
        Some(enabled) => enabled == match self.item {
            ConfigItem::Air | ConfigItem::InputLevel => (reply[16] & 1u8) != 0u8,
            ConfigItem::DirectMonitor | ConfigItem::Msd => reply[16] == 1u8,
        },
        None => true,
    }))]
    #[must_use]
    pub fn decode_switch(self, completion_status: i32, reply: &[u8]) -> Option<bool> {
        if completion_status != 0 {
            return None;
        }
        let value = self.decode_reply(reply)?;
        match self.item {
            ConfigItem::Air | ConfigItem::InputLevel => Some(value & 1 != 0),
            ConfigItem::DirectMonitor | ConfigItem::Msd => (value <= 1).then_some(value == 1),
        }
    }
}

/// Verification entry point: recover the original request by reading its
/// wire fields in little-endian order. A left inverse also proves injectivity.
#[cfg(creusot)]
#[ensures(result == Some(read))]
pub fn recover_encoded_read(read: ConfigRead) -> Option<ConfigRead> {
    let wire = read.encode();
    let item = match wire[16] {
        4 => ConfigItem::Msd,
        7 => ConfigItem::DirectMonitor,
        8 => ConfigItem::InputLevel,
        9 => ConfigItem::Air,
        _ => return None,
    };
    let sequence = u16::from(wire[6]) + 256 * u16::from(wire[7]);
    Some(ConfigRead { item, sequence })
}

#[cfg(kani)]
mod proofs {
    use super::{
        ClockRangeRead, ConfigItem, ConfigRead, INIT_1_REQUEST, INIT_2_REQUEST,
        clock_frequency_request, clock_validity_request, decode_clock_validity,
        decode_init_2_firmware_version, decode_solo_clock_rate, valid_init_1_reply,
    };

    #[kani::proof]
    #[kani::unwind(26)] // complete fixed-size frame comparison
    fn direct_monitor_write_targets_only_the_solo_boolean() {
        let sequence: u16 = kani::any();
        let enabled: bool = kani::any();
        let frame = super::encode_direct_monitor_write(sequence, enabled);
        let [lo, hi] = sequence.to_le_bytes();
        let value = if enabled { 1 } else { 0 };
        let expected = [
            1, 0, 128, 0, 9, 0, lo, hi, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 1, 0, 0, 0, value,
        ];
        kani::assert(
            frame == expected,
            "complete Direct Monitor frame for register 7",
        );
        kani::cover!(enabled && sequence == 0);
        kani::cover!(!enabled && sequence == u16::MAX);
    }

    #[kani::proof]
    #[kani::unwind(17)] // complete fixed-size response header
    fn set_data_reply_requires_the_successful_matching_header() {
        let sequence: u16 = kani::any();
        let status: i32 = kani::any();
        let reply = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let accepted = super::valid_set_data_reply(sequence, status, reply);
        let expected = status == 0
            && reply.len() == 16
            && u32::from_le_bytes([reply[0], reply[1], reply[2], reply[3]]) == 0x0080_0001
            && u16::from_le_bytes([reply[4], reply[5]]) == 0
            && u16::from_le_bytes([reply[6], reply[7]]) == sequence
            && reply[8..] == [0; 8];
        kani::assert(
            accepted == expected,
            "only the successful complete SET_DATA reply matches",
        );
        kani::cover!(accepted && sequence == 0);
        kani::cover!(accepted && sequence == u16::MAX);
    }

    #[kani::proof]
    fn clock_range_requests_preserve_target_and_fit_control_length() {
        let read = ClockRangeRead {
            control_interface: kani::any(),
            clock_source: kani::any(),
        };
        let bytes = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let probe = read.count_request();
        let table = read.table_request(bytes);
        kani::assert(
            probe.is_some() == (read.clock_source != 0),
            "nonzero source for count read",
        );
        // Compute the wire length in u32, independently of the encoder's u16 arithmetic.
        let complete_size = if bytes.len() == 2 {
            2 + 12 * u32::from(u16::from_le_bytes([bytes[0], bytes[1]]))
        } else {
            0
        };
        kani::assert(
            table.is_some()
                == (read.clock_source != 0 && complete_size > 2 && complete_size <= 65535),
            "request a nonempty complete representable table",
        );
        let first: bool = kani::any();
        if let Some(wire) = if first { probe } else { table } {
            kani::assert(
                wire[0] == 0xa1 && wire[1] == 2 && u16::from_le_bytes([wire[2], wire[3]]) == 0x0100,
                "GET RANGE for sampling frequency on the master channel",
            );
            kani::assert(
                u16::from_le_bytes([wire[4], wire[5]])
                    == 256 * u16::from(read.clock_source) + u16::from(read.control_interface),
                "read the resolved source on its own interface",
            );
            kani::assert(
                u32::from(u16::from_le_bytes([wire[6], wire[7]]))
                    == if first { 2 } else { complete_size },
                "request exactly the probe or the entire table without truncation",
            );
        }
        kani::cover!(first && probe.is_some() && bytes.is_empty());
        kani::cover!(!first && table.is_some() && complete_size == 65534);
        kani::cover!(read.clock_source != 0 && table.is_none() && complete_size == 65546);
    }

    #[kani::proof]
    fn clock_validity_request_requires_readable_source() {
        let interface: u8 = kani::any();
        let source: u8 = kani::any();
        let controls: u8 = kani::any();
        let request = clock_validity_request(interface, source, controls);
        let validity = (controls >> 2) & 3;
        kani::assert(
            request.is_some() == (source != 0 && matches!(validity, 1 | 3)),
            "require source ID and readable validity control",
        );
        if let Some(wire) = request {
            kani::assert(
                wire[0] == 0xa1 && wire[1] == 1 && u16::from_le_bytes([wire[2], wire[3]]) == 0x0200,
                "class interface CUR read of master clock validity",
            );
            kani::assert(
                u16::from_le_bytes([wire[4], wire[5]])
                    == 256 * u16::from(source) + u16::from(interface)
                    && u16::from_le_bytes([wire[6], wire[7]]) == 1,
                "one byte from the resolved source and interface",
            );
        }
        kani::cover!(controls == 7 && request.is_some());
        kani::cover!(source != 0 && controls == 3 && request.is_none());
    }

    #[kani::proof]
    fn clock_validity_reply_requires_one_received_byte() {
        let reply = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let result = decode_clock_validity(reply);
        if reply.len() == 1 {
            kani::assert(
                result == Some(reply[0] != 0),
                "decode complete device validity flag",
            );
        } else {
            kani::assert(
                result.is_none(),
                "reject incomplete or overlong validity reply",
            );
        }
        kani::cover!(result == Some(false));
        kani::cover!(result == Some(true) && reply[0] == 255);
        kani::cover!(reply.len() > 1 && result.is_none());
    }

    #[kani::proof]
    fn init_1_request_is_empty_at_sequence_one() {
        let index: usize = kani::any();
        kani::assume(index < INIT_1_REQUEST.len());
        kani::assert(
            INIT_1_REQUEST[index] == u8::from(index == 6),
            "exact INIT_1 request byte",
        );
        kani::cover!(index == 6);
    }

    #[kani::proof]
    #[kani::unwind(17)]
    fn init_1_reply_matches_only_a_successful_empty_response() {
        let reply = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let accepted = valid_init_1_reply(reply);
        if reply.len() == 16 {
            let command = u32::from_le_bytes([reply[0], reply[1], reply[2], reply[3]]);
            let payload = u16::from_le_bytes([reply[4], reply[5]]);
            let sequence = u16::from_le_bytes([reply[6], reply[7]]);
            let success = command == 0 && payload == 0 && sequence <= 1 && reply[8..16] == [0; 8];
            kani::assert(accepted == success, "complete successful INIT_1 response");
            kani::cover!(accepted && sequence == 0);
            kani::cover!(accepted && sequence == 1);
            kani::cover!(!accepted && command == 2);
        } else {
            kani::assert(!accepted, "reject any other transfer length");
        }
    }

    #[kani::proof]
    fn clock_frequency_request_preserves_target() {
        let interface: u8 = kani::any();
        let source: u8 = kani::any();
        let request = clock_frequency_request(interface, source);
        kani::assert(request.is_some() == (source != 0), "requires an entity ID");
        if let Some(wire) = request {
            let index = u16::from_le_bytes([wire[4], wire[5]]);
            kani::assert(wire[0] == 0xa1 && wire[1] == 1, "class interface CUR read");
            kani::assert(
                u16::from_le_bytes([wire[2], wire[3]]) == 0x0100,
                "frequency selector",
            );
            kani::assert(
                index == u16::from(source) * 256 + u16::from(interface),
                "source and interface round-trip",
            );
            kani::assert(
                u16::from_le_bytes([wire[6], wire[7]]) == 4,
                "four-byte data stage",
            );
        }
        kani::cover!(source == 0 && request.is_none());
        kani::cover!(interface == u8::MAX && source == u8::MAX && request.is_some());
    }

    #[kani::proof]
    fn clock_frequency_readback_requires_supported_rate() {
        let reply = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let result = decode_solo_clock_rate(reply);
        if reply.len() == 4 {
            let hz = u32::from_le_bytes([reply[0], reply[1], reply[2], reply[3]]);
            let supported = hz == 44_100
                || hz == 48_000
                || hz == 88_200
                || hz == 96_000
                || hz == 176_400
                || hz == 192_000;
            kani::assert(
                result == supported.then_some(hz),
                "exact supported rate in hertz",
            );
        } else {
            kani::assert(result.is_none(), "reject any other transfer length");
        }
        kani::cover!(result == Some(44_100));
        kani::cover!(result == Some(192_000));
        kani::cover!(reply.len() == 4 && result.is_none());
        kani::cover!(reply.len() > 4 && result.is_none());
    }

    #[kani::proof]
    fn init_2_request_has_only_command_and_sequence() {
        let wire = INIT_2_REQUEST;
        let index: usize = kani::any();
        kani::assume(index < wire.len());
        let expected = match index {
            0 => 2, // command, little endian
            6 => 1, // sequence, little endian
            _ => 0,
        };
        kani::assert(wire[index] == expected, "exact INIT_2 request byte");
        kani::cover!(index == 15);
    }

    #[kani::proof]
    #[kani::unwind(17)]
    fn init_2_reply_returns_exact_firmware_version() {
        let wire: [u8; 101] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= wire.len());
        let result = decode_init_2_firmware_version(&wire[..len]);
        let sequence = u16::from_le_bytes([wire[6], wire[7]]);
        let valid = len == 100
            && u32::from_le_bytes([wire[0], wire[1], wire[2], wire[3]]) == 2
            && u16::from_le_bytes([wire[4], wire[5]]) == 84
            && sequence <= 1
            && wire[8..16] == [0; 8];
        let firmware = u32::from_le_bytes([wire[24], wire[25], wire[26], wire[27]]);
        kani::assert(result == valid.then_some(firmware), "exact INIT_2 reply");
        kani::cover!(sequence == 0 && result == Some(u32::MAX));
        kani::cover!(sequence == 1 && result == Some(0));
        kani::cover!(len == 100 && sequence == 2 && result.is_none());
    }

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

    #[kani::proof]
    #[kani::unwind(18)]
    fn switch_observation_requires_success_matching_frame_and_known_value() {
        let read = ConfigRead {
            item: kani::any(),
            sequence: kani::any(),
        };
        let status: i32 = kani::any();
        let frame = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let actual = read.decode_switch(status, frame);
        let complete = frame.len() == 17
            && u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]) == 0x0080_0000
            && u16::from_le_bytes([frame[4], frame[5]]) == 1
            && u16::from_le_bytes([frame[6], frame[7]]) == read.sequence
            && frame[8..16] == [0; 8];
        let expected = if complete && status == 0 {
            let value = frame[16];
            match read.item {
                ConfigItem::Air | ConfigItem::InputLevel => Some(value % 2 == 1),
                ConfigItem::DirectMonitor | ConfigItem::Msd => match value {
                    0 => Some(false),
                    1 => Some(true),
                    _ => None,
                },
            }
        } else {
            None
        };
        kani::assert(
            actual == expected,
            "only an observed, recognized switch value supplies a state",
        );
        kani::cover!(complete && status == -108 && frame[16] == 1 && actual.is_none());
        kani::cover!(complete && status == 0 && frame[16] == 2 && actual.is_none());
        kani::cover!(complete && frame[16] == 0xfe && actual == Some(false));
        kani::cover!(complete && frame[16] == 0xff && actual == Some(true));
        kani::cover!(complete && matches!(read.item, ConfigItem::Msd) && actual == Some(false));
    }
}

#[cfg(creusot)]
use creusot_std::prelude::{DeepModel, PartialEq, ensures};

/// Which notifications the Solo command transport is ready to handle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(creusot, derive(DeepModel))]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum NotificationMode {
    /// Ignore even ACKs before initialization or after shutdown.
    Disabled,
    /// Initialization commands may receive ACKs before controls are ready.
    AckOnly,
    /// Process ACKs and control-change hints independently.
    ControlsReady,
}

/// Recognized bits of a Gen 3 Solo notification. Change flags carry no values.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(creusot, derive(DeepModel))]
pub struct SoloNotification {
    /// The command ACK bit was delivered; this contains no command or sequence.
    pub command_ack: bool,
    /// Input controls may have changed and need readback.
    pub input_controls_changed: bool,
    /// Direct monitoring may have changed and needs readback.
    pub direct_monitor_changed: bool,
}

impl NotificationMode {
    /// Decode the actual bytes from the same attachment's vendor interrupt IN
    /// completion. Return `None` when disabled, on a USB error, or for the
    /// wrong transfer length. A valid packet can have no recognized bits.
    /// The ACK has no transaction identity; the caller must associate it with
    /// the pending command before reading and validating the framed reply.
    #[must_use]
    #[cfg_attr(creusot, ensures((result != None) == (status == 0i32 && received@.len() == 8 &&
        self != NotificationMode::Disabled)))]
    #[cfg_attr(creusot, ensures(match result {
        Some(flags) => flags.command_ack == ((received[0] & 1u8) != 0u8) &&
            flags.input_controls_changed == (self == NotificationMode::ControlsReady && (received[2] & 128u8) != 0u8) &&
            flags.direct_monitor_changed == (self == NotificationMode::ControlsReady && (received[3] & 1u8) != 0u8),
        None => true,
    }))]
    pub fn decode(self, status: i32, received: &[u8]) -> Option<SoloNotification> {
        if status != 0 || received.len() != 8 || matches!(self, Self::Disabled) {
            return None;
        }
        let controls_ready = matches!(self, Self::ControlsReady);
        // Gen 3a flags are in the first little-endian word. Bytes 4–7 are opaque.
        Some(SoloNotification {
            command_ack: received[0] & 1 != 0,
            input_controls_changed: controls_ready && received[2] & 0x80 != 0,
            direct_monitor_changed: controls_ready && received[3] & 1 != 0,
        })
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn gen3a_interrupt_requires_success_and_filters_by_mode() {
        let mode: NotificationMode = kani::any();
        let status: i32 = kani::any();
        let bytes = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let actual = mode.decode(status, bytes);
        let deliver = mode != NotificationMode::Disabled && status == 0 && bytes.len() == 8;
        kani::assert(
            actual.is_some() == deliver,
            "require an enabled, successful eight-byte completion",
        );
        if let Some(flags) = actual {
            let word = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            let allowed = match mode {
                NotificationMode::Disabled => 0,
                NotificationMode::AckOnly => 0x0000_0001,
                NotificationMode::ControlsReady => 0x0180_0001,
            };
            let reported = u32::from(flags.command_ack)
                | (u32::from(flags.input_controls_changed) << 23)
                | (u32::from(flags.direct_monitor_changed) << 24);
            kani::assert(
                reported == word & allowed,
                "deliver exactly the permitted Gen 3a notification bits",
            );
            kani::cover!(word == u32::MAX && reported == 1);
            kani::cover!(reported == 0x0180_0001);
            kani::cover!(word != 0 && reported == 0);
        }
        kani::cover!(
            mode == NotificationMode::AckOnly
                && bytes.len() == 8
                && bytes[0] == 1
                && status == -108
                && actual.is_none()
        );
    }
}

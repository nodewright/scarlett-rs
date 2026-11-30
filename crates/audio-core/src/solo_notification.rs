/// Which notifications the Solo command transport is ready to handle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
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
    #[must_use]
    pub fn decode(self, _status: i32, _received: &[u8]) -> Option<SoloNotification> {
        None
    }
}

use super::ConfigItem;

impl ConfigItem {
    /// Prepare a switch activation after a matching upload.
    #[must_use]
    pub fn encode_switch_activation(
        self,
        _upload_sequence: u16,
        _upload_status: i32,
        _upload_reply: &[u8],
        _activation_sequence: u16,
    ) -> Option<[u8; 20]> {
        None
    }
}

/// Check the framed reply to the pending switch activation.
#[must_use]
pub fn valid_switch_activation_reply(_sequence: u16, _status: i32, _reply: &[u8]) -> bool {
    false
}

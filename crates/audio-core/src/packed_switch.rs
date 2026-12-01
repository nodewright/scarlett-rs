use super::ConfigRead;

impl ConfigRead {
    /// Prepare a `SET_DATA` frame for Air or input 2 Line/Inst from the raw
    /// reply to this read. The serialized transport supplies the write sequence.
    #[must_use]
    pub fn encode_packed_switch_write(
        self,
        _completion_status: i32,
        _reply: &[u8],
        _write_sequence: u16,
        _enabled: bool,
    ) -> Option<[u8; 25]> {
        None
    }
}

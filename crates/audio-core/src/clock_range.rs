/// Check a Solo rate against a complete, matching UAC2 clock range reply.
#[must_use]
pub fn solo_clock_range_supports(_probed_count: u16, _reply: &[u8], _hz: u32) -> Option<bool> {
    None
}

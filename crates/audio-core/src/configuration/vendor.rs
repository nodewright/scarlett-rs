/// Resolve the interface number for Solo vendor EP0 requests from one complete
/// configuration of an already matched high-speed Solo.
#[must_use]
pub fn solo_vendor_interface(_configuration: &[u8]) -> Option<u8> {
    None
}

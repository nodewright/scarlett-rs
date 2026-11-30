//! Host-side handling of an isochronous capture completion.

/// One submitted packet slot and its matching completion.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct CapturePacket {
    /// Submitted byte offset in the transfer buffer.
    pub offset: usize,
    /// Requested byte count for this slot.
    pub requested_length: u32,
    /// Bytes actually received for this packet.
    pub actual_length: u32,
    /// Per-packet completion status; zero means success.
    pub status: i32,
}

/// Result for one batch; counts are local to this call.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CaptureResult {
    /// Number of bytes filled in FIFO order across the writable grant.
    pub copied_bytes: usize,
    /// Number of packets rejected without copying any of their bytes.
    pub dropped_packets: usize,
}

/// Copy whole received packets in descriptor order into the two spans of one
/// producer-owned byte grant. Count a rejected packet and continue.
#[must_use]
pub fn copy_capture_packets(
    _packets: &[CapturePacket],
    _transfer: &[u8],
    _frame_bytes: u32,
    _endpoint_max: u16,
    _grant: (&mut [u8], &mut [u8]),
) -> CaptureResult {
    CaptureResult::default()
}

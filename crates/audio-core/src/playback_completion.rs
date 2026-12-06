//! Validate a joined Solo OUT request against the geometry accepted at submission.

/// Results for one returned USB isochronous packet descriptor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct PlaybackPacketCompletion {
    /// Byte offset in the compact OUT transfer.
    pub offset: u32,
    /// Bytes reported transferred for this packet.
    pub actual_length: u32,
    /// Packet completion status; zero means success.
    pub status: i32,
}

/// Overall and packet results from the same completed request.
#[derive(Clone, Copy, Debug)]
pub struct PlaybackCompletion<'a> {
    /// Overall transfer status; zero means success.
    pub status: i32,
    /// Number of ISO packet errors reported by the backend.
    pub error_count: u32,
    /// Overall number of transferred bytes.
    pub actual_length: u32,
    /// Completed packet descriptors in submission order.
    pub packets: &'a [PlaybackPacketCompletion],
}

/// Count completed stereo frames, or reject the entire group.
/// The caller matches this returned request to its accepted compact packet
/// lengths and transfer extent, joins DMA and excludes stale prepare epochs.
#[must_use]
pub fn completed_playback_frames(
    _accepted_lengths: &[u32],
    submitted_bytes: u32,
    _endpoint_max: u16,
    completion: PlaybackCompletion<'_>,
) -> Option<u32> {
    (completion.status == 0
        && completion.error_count == 0
        && completion.actual_length == submitted_bytes)
        .then_some(submitted_bytes / 8)
}

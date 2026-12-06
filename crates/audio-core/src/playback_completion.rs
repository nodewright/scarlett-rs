//! Validate a joined Solo OUT request against the geometry accepted at submission.

/// Results for one returned USB isochronous packet descriptor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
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
    accepted_lengths: &[u32],
    submitted_bytes: u32,
    endpoint_max: u16,
    completion: PlaybackCompletion<'_>,
) -> Option<u32> {
    if completion.status != 0
        || completion.error_count != 0
        || completion.actual_length != submitted_bytes
        || !matches!(accepted_lengths.len(), 1 | 2 | 4)
        || completion.packets.len() != accepted_lengths.len()
    {
        return None;
    }

    let mut offset = 0;
    for (&length, packet) in accepted_lengths.iter().zip(completion.packets) {
        if length == 0
            || length > u32::from(endpoint_max)
            || !length.is_multiple_of(8)
            || packet.status != 0
            || packet.offset != offset
            || packet.actual_length != length
        {
            return None;
        }
        // At most four validated u16-sized packets.
        offset += length;
    }
    (offset == submitted_bytes).then_some(offset / 8)
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(5)]
    fn frames_require_exact_compact_successful_packets() {
        let lengths = kani::arbitrary::any_slice_ref_unbounded::<u32>();
        let returned = kani::arbitrary::any_slice_ref_unbounded::<PlaybackPacketCompletion>();
        let submitted = kani::any();
        let max = kani::any();
        let completion = PlaybackCompletion {
            status: kani::any(),
            error_count: kani::any(),
            actual_length: kani::any(),
            packets: returned,
        };
        let frames = completed_playback_frames(lengths, submitted, max, completion);
        let supported = lengths.len().is_power_of_two() && lengths.len() <= 4;
        let mut valid = supported && lengths.len() == returned.len();
        let mut end = 0_u64;
        if valid {
            for i in 0..lengths.len() {
                let p = returned[i];
                let n = lengths[i];
                valid &= p.status == 0
                    && p.actual_length == n
                    && u64::from(p.offset) == end
                    && (1..=u32::from(max)).contains(&n)
                    && n % 8 == 0;
                end += u64::from(p.actual_length);
            }
        }
        valid &= completion.status == 0
            && completion.error_count == 0
            && end == u64::from(submitted)
            && end == u64::from(completion.actual_length);
        kani::assert(
            frames.is_some() == valid,
            "only and all complete matching request groups are admitted",
        );
        if let Some(n) = frames {
            kani::assert(
                u64::from(n) * 8 == end,
                "each completed frame accounts for exactly eight returned bytes",
            );
        }
        kani::cover!(valid && lengths.len() == 1);
        kani::cover!(valid && lengths.len() == 2 && lengths[0] != lengths[1]);
        kani::cover!(valid && lengths.len() == 4 && lengths[2] != lengths[3]);
        kani::cover!(!valid && lengths.len() > 4 && returned.len() == lengths.len());
        kani::cover!(!valid && supported && returned.len() != lengths.len());
    }
}

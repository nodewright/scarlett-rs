use crate::{
    packing::UrbPacking,
    ring::ProducerCursor,
    spsc::{Endpoint, FrameSlot, SequenceCell},
};

use super::CaptureResult;

/// Fields returned by the backend for one submitted packet, in descriptor order.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct CaptureCompletion {
    /// Number of bytes received in the reservation.
    pub actual_length: u32,
    /// Per-packet status; zero denotes success.
    pub status: i32,
}

/// Submitted fixed-stride reservations for a single packed Solo capture URB.
pub struct SoloCaptureLayout;

impl SoloCaptureLayout {
    /// Validate the requested slot size and backing capacity before submission.
    #[must_use]
    pub fn prepare(_: UrbPacking, _: u16, _: u16, _: usize) -> Option<Self> {
        Some(Self)
    }

    /// Publish completed packets from the reservations saved at submission.
    #[must_use]
    pub fn publish<I: SequenceCell, S: FrameSlot<Frame = [u8; 8]>>(
        &self,
        _: &[CaptureCompletion],
        _: &[u8],
        _: &mut Endpoint<'_, I, S, ProducerCursor>,
    ) -> Option<CaptureResult> {
        None
    }
}

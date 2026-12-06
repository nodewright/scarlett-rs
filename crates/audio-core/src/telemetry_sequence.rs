//! Generation and epoch allocation for one attachment's serialized publisher.

/// Reason the publisher is replacing its last stable image.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Publication {
    /// Publish current observations in the same epoch.
    Sample,
    /// Start a new reset epoch.
    Reset,
    /// Publish the final image for this attachment.
    Detach,
}

/// Identity to use for a single admitted publication.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PublicationSequence {
    /// Odd generation to store before replacing the live image.
    pub writing: u64,
    /// Even generation of the new stable image.
    pub stable: u64,
    /// Reset epoch to encode in that image.
    pub epoch: u64,
}

impl Publication {
    /// Plan the next image from the last committed even generation and epoch.
    /// A new attachment can start at `(0, 0)`. Refuse an odd predecessor,
    /// identity exhaustion, or a live update that would spend the final even
    /// generation. Detach never needs a new epoch.
    ///
    /// The caller serializes the whole publication on one still-attached page.
    /// Plan before resetting counters or modifying the mapping. Acknowledge a
    /// reset only after its stable image becomes visible. Close admission on
    /// disconnect so no update can follow `Detached`, even if numbers remain.
    #[must_use]
    pub fn next(self, generation: u64, epoch: u64) -> Option<PublicationSequence> {
        if generation & 1 != 0 {
            return None;
        }
        let stable = generation.checked_add(2)?;
        if stable == u64::MAX - 1 && self != Self::Detach {
            return None;
        }
        Some(PublicationSequence {
            writing: stable - 1,
            stable,
            epoch: epoch.checked_add(u64::from(self == Self::Reset))?,
        })
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn live_publications_leave_a_distinct_terminal_generation() {
        let generation: u64 = kani::any();
        let epoch: u64 = kani::any();
        let action: Publication = kani::any();
        let next = action.next(generation, epoch);

        let max = u128::from(u64::MAX);
        let room_needed = if action == Publication::Detach { 2 } else { 4 };
        let next_epoch = u128::from(epoch) + u128::from(action == Publication::Reset);
        assert_eq!(
            next.is_some(),
            generation % 2 == 0 && u128::from(generation) + room_needed <= max && next_epoch <= max
        );
        if let Some(step) = next {
            assert_eq!(u128::from(step.writing), u128::from(generation) + 1);
            assert_eq!(u128::from(step.stable), u128::from(generation) + 2);
            assert_eq!(u128::from(step.epoch), next_epoch);
            if action != Publication::Detach {
                let final_step = Publication::Detach.next(step.stable, step.epoch).unwrap();
                assert!(final_step.writing > step.stable && final_step.stable > final_step.writing);
                assert_eq!(final_step.epoch, step.epoch);
            }
        }
        kani::cover!(action == Publication::Reset && generation == u64::MAX - 5 && next.is_some());
        kani::cover!(action == Publication::Sample && generation == u64::MAX - 3 && next.is_none());
        kani::cover!(
            action == Publication::Detach
                && generation == u64::MAX - 3
                && epoch == u64::MAX
                && next.is_some()
        );
        kani::cover!(
            action == Publication::Reset && generation == 0 && epoch == u64::MAX && next.is_none()
        );
    }
}

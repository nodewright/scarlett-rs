//! Host-side USB packet grouping for a serialized stream owner.

use crate::lifecycle::{Lifecycle, Phase};

/// Number of high-speed service intervals grouped in one Solo URB.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum UrbPacking {
    /// One microframe.
    One = 1,
    /// Two microframes.
    Two = 2,
    /// Four microframes.
    Four = 4,
}

impl UrbPacking {
    /// One packet per 125 µs service interval of the recognized altsetting.
    #[must_use]
    pub const fn microframes(self) -> u8 {
        self as u8
    }

    /// Apply a packet grouping to the idle stream owner. Refusal preserves
    /// the previous setting. Serialize this operation with prepare and start.
    #[must_use]
    pub fn retune(&mut self, owner: &Lifecycle, microframes: u32) -> bool {
        if owner.phase() != Phase::Idle {
            return false;
        }
        *self = match microframes {
            1 => Self::One,
            2 => Self::Two,
            4 => Self::Four,
            _ => return false,
        };
        true
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn retuning_preserves_packing_unless_idle_and_supported() {
        let owner: Lifecycle = kani::any();
        let old: UrbPacking = kani::any();
        let requested: u32 = kani::any();
        let mut packing = old;
        let accepted = packing.retune(&owner, requested);
        let allowed = requested.is_power_of_two() && requested <= 4;
        kani::assert(
            accepted == (owner.phase() == Phase::Idle && allowed),
            "accept only exact supported counts in Idle",
        );
        if accepted {
            kani::assert(
                u32::from(packing.microframes()) == requested,
                "apply the requested grouping",
            );
        } else {
            kani::assert(packing == old, "refusal preserves the previous grouping");
        }
        kani::cover!(accepted && packing != old);
        kani::cover!(!accepted && owner.phase() == Phase::Idle && requested == 258);
        kani::cover!(!accepted && owner.phase() == Phase::Running && requested == 2);
    }
}

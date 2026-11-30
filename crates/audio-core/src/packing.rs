//! Host-side USB packet grouping for a serialized stream owner.

use crate::lifecycle::Lifecycle;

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
    pub fn retune(&mut self, _owner: &Lifecycle, _microframes: u32) -> bool {
        false
    }
}

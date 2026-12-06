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
    /// Plan the next image from the last committed generation and epoch.
    #[must_use]
    pub fn next(self, generation: u64, epoch: u64) -> Option<PublicationSequence> {
        if generation & 1 != 0 {
            return None;
        }
        Some(PublicationSequence {
            writing: generation.checked_add(1)?,
            stable: generation.checked_add(2)?,
            epoch: epoch.checked_add(u64::from(self == Self::Reset))?,
        })
    }
}

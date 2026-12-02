//! Serialized host-side USB request accounting for one stream.

use crate::lifecycle::{Event, Lifecycle};

/// Stable identity borrowed for one request owner.
#[derive(Default)]
pub struct StreamIdentity(u8);

/// Callback context for a reservation; copies identify the same request.
#[derive(Clone, Copy)]
pub struct RequestId<'a> {
    _identity: &'a u8,
    slot: usize,
}

/// One stream's lifecycle and outstanding reservations.
pub struct RequestOwner<'a, const N: usize> {
    identity: &'a u8,
    life: Lifecycle,
}

impl StreamIdentity {
    /// Begin with a detached stream and `N` reusable submission slots.
    pub fn requests<const N: usize>(&mut self) -> RequestOwner<'_, N> {
        RequestOwner {
            identity: &self.0,
            life: Lifecycle::default(),
        }
    }
}

impl<'a, const N: usize> RequestOwner<'a, N> {
    /// Observe the underlying stream state.
    #[must_use]
    pub fn lifecycle(&self) -> &Lifecycle {
        &self.life
    }

    /// Apply a stream event other than raw submission or retirement.
    #[must_use]
    pub fn apply(&mut self, event: Event) -> bool {
        !matches!(event, Event::Submit | Event::Retire) && self.life.apply(event)
    }

    /// Reserve a slot before handing its transfer to USB.
    #[must_use]
    pub fn reserve(&mut self, slot: usize) -> Option<RequestId<'a>> {
        (slot < N && self.life.apply(Event::Submit)).then_some(RequestId {
            _identity: self.identity,
            slot,
        })
    }

    /// Finish the matching submission and return its reusable slot.
    #[must_use]
    pub fn finish(&mut self, id: RequestId<'_>) -> Option<usize> {
        self.life.apply(Event::Retire).then_some(id.slot)
    }
}

//! Serialized host-side USB request accounting for one stream.
//! Request IDs account for obligations; they do not carry DMA ownership.
//! Serialize operations on the owner, but release any callback-visible lock
//! before calling USB or waiting for completions.

use crate::lifecycle::{Event, Lifecycle};
use core::{num::NonZeroU64, ptr};

/// A separate identity for each stream owner. Its byte gives it a distinct
/// address even on two otherwise identical attachments. The byte's value is
/// immaterial; the exclusive initial borrow keeps its address live and unique.
#[derive(Default)]
pub struct StreamIdentity(u8);

/// Callback context for a reservation; copies identify the same request.
#[derive(Clone, Copy)]
pub struct RequestId<'a> {
    identity: &'a u8,
    slot: usize,
    serial: NonZeroU64,
}

/// A completion handed to a single worker.
#[must_use]
pub struct DeferredRequest<'a>(RequestId<'a>);

/// One stream's lifecycle and outstanding reservations.
pub struct RequestOwner<'a, const N: usize> {
    identity: &'a u8,
    life: Lifecycle,
    live: [Option<NonZeroU64>; N],
    next: Option<NonZeroU64>,
}

impl StreamIdentity {
    /// Begin with a detached stream and `N` reusable submission slots.
    /// Keep this owner and the callback contexts alive until every request
    /// and any deferred work have finished. Dropping it does not cancel USB.
    ///
    /// ```compile_fail
    /// use audio_core::requests::StreamIdentity;
    /// let mut identity = StreamIdentity::default();
    /// let mut first = identity.requests::<2>();
    /// let id = first.reserve(0);
    /// let mut another = identity.requests::<2>();
    /// if let Some(id) = id { let _ = another.finish(id); }
    /// ```
    pub fn requests<const N: usize>(&mut self) -> RequestOwner<'_, N> {
        RequestOwner {
            identity: &self.0,
            life: Lifecycle::default(),
            live: [None; N],
            next: Some(NonZeroU64::MIN),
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
    /// Save this exact ID with the callback context before submitting. Return
    /// `None` without progress on an occupied/invalid slot, closed admission,
    /// count overflow, or exhaustion of this owner's non-repeating serials.
    #[must_use]
    pub fn reserve(&mut self, slot: usize) -> Option<RequestId<'a>> {
        let entry = self.live.get_mut(slot)?;
        let serial = self.next?;
        if entry.is_some() || !self.life.apply(Event::Submit) {
            return None;
        }
        *entry = Some(serial);
        self.next = serial.checked_add(1);
        Some(RequestId {
            identity: self.identity,
            slot,
            serial,
        })
    }

    /// Finish the matching submission and return its reusable slot.
    /// Call on submit refusal, or after matching giveback/acknowledged
    /// cancellation and the last use by driver work. An unlink request alone
    /// is insufficient. Duplicate, stale or foreign IDs make no change.
    #[must_use]
    pub fn finish(&mut self, id: RequestId<'_>) -> Option<usize> {
        let entry = self.live.get_mut(id.slot)?;
        if !ptr::eq(id.identity, self.identity)
            || *entry != Some(id.serial)
            || !self.life.apply(Event::Retire)
        {
            return None;
        }
        *entry = None;
        Some(id.slot)
    }

    /// Hand a matching giveback to the worker without releasing its slot.
    #[must_use]
    pub fn defer<'id>(&mut self, id: RequestId<'id>) -> Option<DeferredRequest<'id>> {
        Some(DeferredRequest(id))
    }

    /// Run final delivery if still running, then retire the work.
    ///
    /// # Errors
    /// Returns the token if it does not match this owner.
    pub fn finish_deferred<'id, T>(
        &mut self,
        work: DeferredRequest<'id>,
        deliver: impl FnOnce(usize) -> T,
    ) -> Result<Option<T>, DeferredRequest<'id>> {
        let Some(slot) = self.finish(work.0) else {
            return Err(work);
        };
        Ok((self.life.phase() == crate::lifecycle::Phase::Running).then(|| deliver(slot)))
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::lifecycle::Phase;

    #[kani::proof]
    #[kani::unwind(4)]
    fn ids_preserve_live_slots_and_lifecycle_count() {
        let mut identity = StreamIdentity::default();
        let foreign = StreamIdentity::default();
        let mut owner = identity.requests::<2>();
        let before = [NonZeroU64::new(kani::any()), NonZeroU64::new(kani::any())];
        let issued_next = NonZeroU64::new(kani::any());
        // At entry, the count matches the occupied slots and every live serial
        // has already been issued. None means the serial space was exhausted.
        let count = u16::from(before[0].is_some()) + u16::from(before[1].is_some());
        for serial in before.into_iter().flatten() {
            kani::assume(issued_next.is_none_or(|next| serial < next));
        }
        owner.life = kani::any();
        kani::assume(owner.life.inflight() == count);
        owner.live = before;
        owner.next = issued_next;
        let phase = owner.life.phase();
        let powered = owner.life.power_held();

        let mut expected = before;
        let mut expected_next = issued_next;
        let slot: usize = kani::any();
        if kani::any() {
            let accept =
                phase == Phase::Running && issued_next.is_some() && before.get(slot) == Some(&None);
            let result = owner.reserve(slot);
            kani::assert(
                result.is_some() == accept,
                "reserve only an available slot and serial while running",
            );
            if let Some(id) = result {
                assert!(ptr::eq(id.identity, owner.identity));
                assert_eq!(id.slot, slot);
                assert_eq!(Some(id.serial), issued_next);
                expected[slot] = Some(id.serial);
                expected_next = id.serial.checked_add(1);
            }
            kani::cover!(accept && issued_next == Some(NonZeroU64::MAX));
            kani::cover!(
                !accept
                    && issued_next.is_none()
                    && phase == Phase::Running
                    && slot == 0
                    && before[0].is_none()
            );
        } else {
            let same_owner: bool = kani::any();
            let serial = NonZeroU64::new(kani::any()).unwrap_or(NonZeroU64::MIN);
            let id = RequestId {
                slot,
                serial,
                identity: if same_owner {
                    owner.identity
                } else {
                    &foreign.0
                },
            };
            let matches = before.get(slot) == Some(&Some(serial));
            let retired = owner.finish(id);
            kani::assert(
                retired == (same_owner && matches).then_some(slot),
                "only the matching owner's live slot and serial retire",
            );
            if same_owner && matches {
                expected[slot] = None;
            }
            kani::cover!(!same_owner && matches);
            kani::cover!(same_owner && matches && phase == Phase::Disconnecting && count == 2);
            kani::cover!(same_owner && slot == 0 && before[0].is_some_and(|newer| newer > serial));
        }
        for (actual, expected_slot) in owner.live.iter().zip(expected) {
            kani::assert(*actual == expected_slot, "change exactly the accepted slot");
        }
        kani::assert(
            owner.next == expected_next,
            "only a reservation advances the serial and exhaustion never wraps",
        );
        kani::assert(
            owner.life.inflight()
                == u16::from(expected[0].is_some()) + u16::from(expected[1].is_some()),
            "the lifecycle count is the number of unretired slots",
        );
        assert_eq!(owner.life.phase(), phase);
        assert_eq!(owner.life.power_held(), powered);
    }
}

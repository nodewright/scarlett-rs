//! Serialized host-side USB request accounting for one stream.
//! Request IDs account for obligations; they do not carry DMA ownership.
//! Serialize operations on the owner, but release any callback-visible lock
//! before calling USB or waiting for completions.

use crate::lifecycle::{Event, Lifecycle, Phase};
use core::{num::NonZeroU64, ptr};

pub mod tuning;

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

/// The right to finish one handed-back request after its final worker access.
/// Dropping this token does not cancel the work or free the slot. Keep it
/// recoverable if scheduling the worker can fail. The token borrows the stream
/// identity; it cannot extend an attachment's lifetime to satisfy a workqueue.
///
/// ```compile_fail
/// use audio_core::requests::DeferredRequest;
/// fn duplicate<'a>(work: DeferredRequest<'a>) -> DeferredRequest<'a> {
///     work.clone()
/// }
/// ```
#[must_use = "finish the deferred work before reusing its slot"]
pub struct DeferredRequest<'a>(RequestId<'a>);

#[derive(Clone, Copy, Eq, PartialEq)]
enum Reservation {
    Reserved(NonZeroU64),
    Deferred(NonZeroU64),
}

// Keep both fields live through the last CPU use, including stack unwinding.
// Construct only for a matched occupied slot with a positive count.
struct RetireOnReturn<'a> {
    entry: &'a mut Option<Reservation>,
    life: &'a mut Lifecycle,
}

impl Drop for RetireOnReturn<'_> {
    fn drop(&mut self) {
        if self.life.apply(Event::Retire) {
            *self.entry = None;
        }
    }
}

/// One stream's lifecycle and outstanding reservations.
pub struct RequestOwner<'a, const N: usize> {
    identity: &'a u8,
    life: Lifecycle,
    // Per-direction admission ceiling. Until tuned, only the slots and the
    // lifecycle's representable count bound a reservation.
    queue_depth: u32,
    live: [Option<Reservation>; N],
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
            queue_depth: u32::from(u16::MAX),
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
    /// a full per-direction queue, count overflow, or exhausted serials.
    #[must_use]
    pub fn reserve(&mut self, slot: usize) -> Option<RequestId<'a>> {
        let entry = self.live.get_mut(slot)?;
        let serial = self.next?;
        if entry.is_some()
            || u32::from(self.life.inflight()) >= self.queue_depth
            || !self.life.apply(Event::Submit)
        {
            return None;
        }
        *entry = Some(Reservation::Reserved(serial));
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
    /// is insufficient. A copied ID cannot retire a reservation handed to
    /// [`Self::defer`]. Duplicate, stale or foreign IDs make no change.
    #[must_use]
    pub fn finish(&mut self, id: RequestId<'_>) -> Option<usize> {
        self.finish_held(id, Reservation::Reserved(id.serial), |slot| slot)
    }

    /// Finish a periodic request and decide its next reservation under the
    /// same serialized owner access. Call after matching giveback and the
    /// last use of the completed generation's buffer and descriptors.
    ///
    /// `Ok(Some(id))` reserves the same slot with a fresh ID. Save that ID
    /// before submitting, and release the owner lock around USB. If the
    /// submit is refused, roll back **that ID** with [`Self::finish`].
    /// `Ok(None)` retired the request without replacement because admission
    /// closed or the serial space was exhausted. A reservation is not USB
    /// acceptance, and an empty ledger is not a callback join.
    ///
    /// # Errors
    /// Returns an unmatched or worker-held ID without changing the owner.
    pub fn reserve_successor<'id>(
        &mut self,
        completed: RequestId<'id>,
    ) -> Result<Option<RequestId<'a>>, RequestId<'id>> {
        let slot = self.finish(completed).ok_or(completed)?;
        Ok(self.reserve(slot))
    }

    fn matches(&self, id: RequestId<'_>, expected: Reservation) -> bool {
        ptr::eq(id.identity, self.identity) && self.live.get(id.slot) == Some(&Some(expected))
    }

    fn finish_held<T>(
        &mut self,
        id: RequestId<'_>,
        expected: Reservation,
        last_use: impl FnOnce(usize) -> T,
    ) -> Option<T> {
        if !self.matches(id, expected) || self.life.inflight() == 0 {
            return None;
        }
        let _retire = RetireOnReturn {
            entry: &mut self.live[id.slot],
            life: &mut self.life,
        };
        Some(last_use(id.slot))
    }

    /// Hand a matching giveback to the worker without releasing its slot.
    /// This also works during a drain: outstanding driver work still needs
    /// an owner. The driver must retain the CPU-owned buffer with the token.
    #[must_use]
    pub fn defer<'id>(&mut self, id: RequestId<'id>) -> Option<DeferredRequest<'id>> {
        if !self.matches(id, Reservation::Reserved(id.serial)) {
            return None;
        }
        self.live[id.slot] = Some(Reservation::Deferred(id.serial));
        Some(DeferredRequest(id))
    }

    /// Run `deliver` once on the matching slot if still running, then retire
    /// the work. `Ok(None)` retired without delivery after admission closed.
    /// The caller orders captures, verifies USB status and owns the returned
    /// buffer. Keep the closure short: it runs under serialized owner access.
    /// Neither its result nor queued work may retain access to the slot's
    /// buffer after the closure returns. If it unwinds, retirement
    /// follows its stack cleanup. Aborting does not run destructors.
    ///
    /// # Errors
    /// Returns the token if it does not match this owner.
    pub fn finish_deferred<'id, T>(
        &mut self,
        work: DeferredRequest<'id>,
        deliver: impl FnOnce(usize) -> T,
    ) -> Result<Option<T>, DeferredRequest<'id>> {
        let id = work.0;
        let running = self.life.phase() == Phase::Running;
        self.finish_held(id, Reservation::Deferred(id.serial), |slot| {
            running.then(|| deliver(slot))
        })
        .ok_or(work)
    }

    /// Like [`Self::finish_deferred`], but while running deliver only the
    /// oldest live reservation. During drain, matching work can retire in
    /// any order without delivery.
    ///
    /// Use for one capture pipe whose submitter reserves in stream order.
    /// Use this path for every delivery on that pipe. Retire a refused
    /// submission with [`Self::finish`]; serials need not be consecutive.
    /// This does not infer bus order from racing submissions or callbacks.
    /// Before calling, establish CPU ownership and join other users of the
    /// buffer. The delivery closure may make the final access to that slot.
    ///
    /// # Errors
    /// Returns the token without calling `deliver` or changing the owner if
    /// it does not match, or an earlier reservation is still live while
    /// running. Keep the matching buffer with the returned token, outside
    /// the closure, and retry after earlier work retires or admission closes.
    pub fn finish_deferred_in_order<'id, T>(
        &mut self,
        work: DeferredRequest<'id>,
        deliver: impl FnOnce(usize) -> T,
    ) -> Result<Option<T>, DeferredRequest<'id>> {
        let earlier = |entry: &Reservation| match entry {
            Reservation::Reserved(serial) | Reservation::Deferred(serial) => {
                *serial < work.0.serial
            }
        };
        if self.life.phase() == Phase::Running && self.live.iter().flatten().any(earlier) {
            return Err(work);
        }
        self.finish_deferred(work, deliver)
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    fn arbitrary_slot() -> Option<Reservation> {
        NonZeroU64::new(kani::any()).map(|serial| {
            if kani::any() {
                Reservation::Reserved(serial)
            } else {
                Reservation::Deferred(serial)
            }
        })
    }

    fn seed_ledger(owner: &mut RequestOwner<'_, 2>) {
        let before = [arbitrary_slot(), arbitrary_slot()];
        let issued_next = NonZeroU64::new(kani::any());
        // At entry, the count matches the occupied slots and every live serial
        // has already been issued. None means the serial space was exhausted.
        let count = u16::from(before[0].is_some()) + u16::from(before[1].is_some());
        for entry in before.into_iter().flatten() {
            let (Reservation::Reserved(serial) | Reservation::Deferred(serial)) = entry;
            kani::assume(issued_next.is_none_or(|next| serial < next));
        }
        owner.life = kani::any();
        kani::assume(owner.life.inflight() == count);
        owner.live = before;
        owner.next = issued_next;
    }

    #[kani::proof]
    #[kani::unwind(8)]
    fn six_slot_reservation_counts_deferred_work_against_the_direction_limit() {
        let mut identity = StreamIdentity::default();
        let mut owner = identity.requests::<6>();
        let before = core::array::from_fn(|_| arbitrary_slot());
        let count = before.iter().flatten().count();
        owner.live = before;
        owner.life = kani::any();
        kani::assume(usize::from(owner.life.inflight()) == count);
        owner.queue_depth = kani::any();
        let next = NonZeroU64::new(kani::any());
        owner.next = next;
        let slot: usize = kani::any();
        let can_reserve = before.get(slot) == Some(&None)
            && owner.life.phase() == Phase::Running
            && next.is_some()
            && count < owner.queue_depth as usize;
        let result = owner.reserve(slot);
        assert_eq!(result.is_some(), can_reserve);
        let mut expected = before;
        if let Some(id) = result {
            assert_eq!(id.slot, slot);
            assert_eq!(Some(id.serial), next);
            expected[slot] = Some(Reservation::Reserved(id.serial));
            assert_eq!(owner.next, id.serial.checked_add(1));
            assert_eq!(usize::from(owner.life.inflight()), count + 1);
            assert!(u32::from(owner.life.inflight()) <= owner.queue_depth);
            kani::cover!(slot == 5 && owner.queue_depth == 4 && count == 3);
        } else {
            assert_eq!(owner.next, next);
            assert_eq!(usize::from(owner.life.inflight()), count);
            kani::cover!(
                count == 4
                    && owner.queue_depth == 4
                    && slot == 0
                    && before[0].is_none()
                    && matches!(before[5], Some(Reservation::Deferred(_)))
                    && owner.life.phase() == Phase::Running
                    && next.is_some()
            );
        }
        assert!(owner.live == expected);
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn ids_preserve_live_slots_and_lifecycle_count() {
        let mut identity = StreamIdentity::default();
        let foreign = StreamIdentity::default();
        let mut owner = identity.requests::<2>();
        seed_ledger(&mut owner);
        let before = owner.live;
        let issued_next = owner.next;
        let count = owner.life.inflight();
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
                expected[slot] = Some(Reservation::Reserved(id.serial));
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
            let matches = before.get(slot) == Some(&Some(Reservation::Reserved(serial)));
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
            kani::cover!(
                same_owner
                    && slot == 0
                    && matches!(before[0], Some(Reservation::Reserved(newer)) if newer > serial)
            );
            kani::cover!(
                same_owner && slot == 0 && before[0] == Some(Reservation::Deferred(serial))
            );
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

    #[kani::proof]
    #[kani::unwind(4)]
    fn callback_successor_requires_matched_giveback_and_open_admission() {
        let mut identity = StreamIdentity::default();
        let foreign = StreamIdentity::default();
        let mut owner = identity.requests::<2>();
        seed_ledger(&mut owner);
        let mut expected = owner.live;
        let phase = owner.life.phase();
        let powered = owner.life.power_held();
        let next = owner.next;
        let mut expected_next = next;
        let slot: usize = kani::any();
        let serial = NonZeroU64::new(kani::any()).unwrap_or(NonZeroU64::MIN);
        let same_owner: bool = kani::any();
        let id = RequestId {
            slot,
            serial,
            identity: if same_owner {
                owner.identity
            } else {
                &foreign.0
            },
        };
        let entry = expected.get(slot).copied().flatten();
        let matched = same_owner && entry == Some(Reservation::Reserved(serial));
        let replace = matched && phase == Phase::Running && next.is_some();
        let result = owner.reserve_successor(id);
        kani::assert(
            result.is_ok() == matched,
            "only matching giveback can retire or reserve",
        );
        match result {
            Ok(Some(successor)) => {
                assert!(replace);
                assert!(ptr::eq(successor.identity, owner.identity));
                assert_eq!(successor.slot, slot);
                assert_eq!(Some(successor.serial), next);
                assert!(successor.serial > serial);
                expected[slot] = Some(Reservation::Reserved(successor.serial));
                expected_next = successor.serial.checked_add(1);
            }
            Ok(None) => {
                assert!(matched && !replace);
                expected[slot] = None;
            }
            Err(returned) => {
                assert!(ptr::eq(returned.identity, id.identity));
                assert_eq!(returned.slot, id.slot);
                assert_eq!(returned.serial, id.serial);
            }
        }
        assert!(owner.live == expected);
        assert_eq!(owner.next, expected_next);
        assert_eq!(owner.life.phase(), phase);
        assert_eq!(owner.life.power_held(), powered);
        assert_eq!(
            owner.life.inflight(),
            u16::from(expected[0].is_some()) + u16::from(expected[1].is_some())
        );
        kani::cover!(replace && next == Some(NonZeroU64::MAX));
        kani::cover!(matched && next.is_none() && phase == Phase::Running);
        kani::cover!(matched && phase == Phase::Stopping);
        kani::cover!(!same_owner && entry == Some(Reservation::Reserved(serial)));
        kani::cover!(same_owner && entry == Some(Reservation::Deferred(serial)));
        kani::cover!(same_owner && slot == 1 && entry.is_none() && phase == Phase::Running);
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn deferred_owner_controls_delivery_and_retirement() {
        let mut identity = StreamIdentity::default();
        let foreign = StreamIdentity::default();
        let mut owner = identity.requests::<2>();
        seed_ledger(&mut owner);
        let mut expected = owner.live;
        let next = owner.next;
        let powered = owner.life.power_held();
        let phase = owner.life.phase();
        let same_owner: bool = kani::any();
        let slot: usize = kani::any();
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
        let entry = expected.get(slot).copied().flatten();
        if kani::any() {
            let matches = same_owner && entry == Some(Reservation::Reserved(serial));
            let token = owner.defer(id);
            kani::assert(
                token.is_some() == matches,
                "only the matching reservation can hand off to a worker",
            );
            if let Some(DeferredRequest(saved)) = token {
                assert!(ptr::eq(saved.identity, id.identity));
                assert_eq!(saved.slot, slot);
                assert_eq!(saved.serial, serial);
                expected[slot] = Some(Reservation::Deferred(serial));
            }
            kani::cover!(matches && phase == Phase::Disconnecting);
            kani::cover!(same_owner && entry == Some(Reservation::Deferred(serial)));
        } else {
            // Check even tokens with an index, identity or serial a safe client
            // could not have obtained from this owner.
            let matches = same_owner && entry == Some(Reservation::Deferred(serial));
            let delivery = matches && phase == Phase::Running;
            let mut observed = None;
            let result = owner.finish_deferred(DeferredRequest(id), |actual| {
                observed = Some(actual);
                actual
            });
            kani::assert(
                result.is_ok() == matches,
                "only the matching worker can finish",
            );
            kani::assert(
                observed == delivery.then_some(slot),
                "delivery requires both a matching worker and a running stream",
            );
            match result {
                Ok(value) => {
                    assert_eq!(value, delivery.then_some(slot));
                    expected[slot] = None;
                }
                Err(DeferredRequest(returned)) => {
                    assert!(ptr::eq(returned.identity, id.identity));
                    assert_eq!(returned.slot, slot);
                    assert_eq!(returned.serial, serial);
                }
            }
            kani::cover!(delivery);
            kani::cover!(matches && phase == Phase::Disconnecting);
            kani::cover!(!same_owner && entry == Some(Reservation::Deferred(serial)));
        }
        kani::assert(
            owner.live == expected,
            "only the accepted slot changes ownership",
        );
        assert_eq!(
            owner.life.inflight(),
            u16::from(expected[0].is_some()) + u16::from(expected[1].is_some())
        );
        assert_eq!(owner.life.power_held(), powered);
        assert_eq!(owner.life.phase(), phase);
        assert_eq!(owner.next, next);
    }

    #[kani::proof]
    #[kani::unwind(5)]
    fn ordered_delivery_waits_for_every_older_live_request() {
        let mut identity = StreamIdentity::default();
        let foreign = StreamIdentity::default();
        let mut owner = identity.requests::<2>();
        seed_ledger(&mut owner);
        let before = owner.live;
        let count = owner.life.inflight();
        let phase = owner.life.phase();
        let powered = owner.life.power_held();
        let next = owner.next;
        let same: bool = kani::any();
        let slot: usize = kani::any();
        let serial = NonZeroU64::new(kani::any()).unwrap_or(NonZeroU64::MIN);
        let id = RequestId {
            identity: if same { owner.identity } else { &foreign.0 },
            slot,
            serial,
        };
        let matching = same && before.get(slot) == Some(&Some(Reservation::Deferred(serial)));
        // For a matching ID the only possible blocker is the opposite slot.
        let other = if slot == 0 { before[1] } else { before[0] };
        let older = match other {
            None => false,
            Some(Reservation::Reserved(n) | Reservation::Deferred(n)) => n < serial,
        };
        let running = phase == Phase::Running;
        let retire = matching && !(running && older);
        let mut calls = 0;
        let result = owner.finish_deferred_in_order(DeferredRequest(id), |actual| {
            calls += 1;
            actual
        });
        kani::assert(
            result.is_ok() == retire,
            "while running, an older reserved or deferred slot blocks retirement",
        );
        assert_eq!(calls, u8::from(retire && running));
        let mut expected = before;
        match result {
            Ok(value) => {
                assert_eq!(value, running.then_some(slot));
                expected[slot] = None;
            }
            Err(DeferredRequest(saved)) => {
                assert!(ptr::eq(saved.identity, id.identity));
                assert_eq!(saved.slot, slot);
                assert_eq!(saved.serial, serial);
            }
        }
        assert!(owner.live == expected);
        assert_eq!(owner.life.inflight(), count - u16::from(retire));
        assert_eq!(owner.life.phase(), phase);
        assert_eq!(owner.life.power_held(), powered);
        assert_eq!(owner.next, next);
        kani::cover!(
            matching && running && older && matches!(other, Some(Reservation::Reserved(_)))
        );
        kani::cover!(
            matching && running && older && matches!(other, Some(Reservation::Deferred(_)))
        );
        kani::cover!(retire && running && serial == NonZeroU64::MAX);
        kani::cover!(retire && older && phase == Phase::Disconnecting);
        kani::cover!(!same && before.get(slot) == Some(&Some(Reservation::Deferred(serial))));
    }
}

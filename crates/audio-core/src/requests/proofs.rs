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

use audio_core::{
    lifecycle::{Event, Lifecycle},
    packing::UrbPacking,
};

#[test]
fn change_only_to_an_exact_supported_grouping_while_idle() {
    let mut owner = Lifecycle::default();
    assert!(owner.apply(Event::Probe));
    assert!(owner.apply(Event::ProbeReady));
    let mut packing = UrbPacking::One;
    for (count, expected) in [
        (2, UrbPacking::Two),
        (2, UrbPacking::Two),
        (4, UrbPacking::Four),
        (1, UrbPacking::One),
    ] {
        assert!(
            packing.retune(&owner, count),
            "apply each allowed packet grouping while idle"
        );
        assert_eq!(packing, expected);
        assert_eq!(u32::from(packing.microframes()), count);
    }
    for invalid in [0, 3, 5, 0x101, 0x102, 0x104, u32::MAX] {
        assert!(!packing.retune(&owner, invalid));
        assert_eq!(packing, UrbPacking::One);
    }
}

#[test]
fn retirement_and_power_release_alone_do_not_reopen_tuning() {
    let mut owner = Lifecycle::default();
    let mut packing = UrbPacking::Two;
    assert!(!packing.retune(&owner, 4));
    assert!(owner.apply(Event::Probe));
    assert!(!packing.retune(&owner, 4));
    assert!(owner.apply(Event::ProbeReady));
    for event in [
        Event::Prepare,
        Event::Start,
        Event::Submit,
        Event::Stop,
        Event::Retire,
        Event::PowerReleased,
    ] {
        assert!(owner.apply(event));
        assert!(!packing.retune(&owner, 4));
        assert!(!packing.retune(&owner, 2));
        assert_eq!(packing, UrbPacking::Two);
    }
    assert!(owner.apply(Event::Drained));
    assert!(packing.retune(&owner, 4));
    for event in [Event::Suspend, Event::Drained] {
        assert!(owner.apply(event));
        assert!(!packing.retune(&owner, 1));
        assert_eq!(packing, UrbPacking::Four);
    }
    assert!(owner.apply(Event::Restored));
    assert!(packing.retune(&owner, 1));
    assert!(owner.apply(Event::Disconnect));
    assert!(!packing.retune(&owner, 2));
    assert!(owner.apply(Event::Drained));
    assert!(!packing.retune(&owner, 2));
    assert_eq!(packing, UrbPacking::One);
}

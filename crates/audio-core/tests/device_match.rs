use audio_core::matches_solo_device;

#[test]
fn matches_only_the_high_speed_solo_gen3() {
    assert!(
        matches_solo_device(0x1235, 0x8211, true),
        "stock high-speed Solo must match"
    );
    assert!(!matches_solo_device(0x1235, 0x8211, false));
    assert!(!matches_solo_device(0x1234, 0x8211, true));
    assert!(!matches_solo_device(0x1235, 0x8210, true));
    assert!(!matches_solo_device(0x3512, 0x1182, true));
}

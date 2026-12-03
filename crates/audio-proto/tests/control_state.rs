use audio_proto::control_state::{ControlReadback, ControlState};

#[test]
fn v1_controls_require_independent_verification() {
    // Frozen v1 fields, written independently of the production encoder.
    let v1 = [
        0x53, 0x52, 0x43, 0x53, 0, 0, 1, 0, 24, 0, 0, 0, 0, 0, 0, 0, 13, 0, 0, 0, 9, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0,
    ];
    let observed = ControlReadback {
        air_enabled: Some(true),
        inst_enabled: None,
        direct_monitor_enabled: Some(false),
        msd_disabled: Some(true),
    };
    assert_eq!(
        ControlState::decode(&v1),
        Some(observed),
        "distinguish verified off from unknown in the v1 switch reply"
    );
    assert_eq!(ControlState::new(observed).as_bytes(), v1);
    let mut newer = v1;
    newer[4] = 3; // same major, appended minor
    newer[8] = 32;
    newer[15] = 0xff; // unknown output flags
    newer[19] = 0xff; // unknown verified bits
    newer[20] |= 2; // an Inst value without Inst verification
    newer[23] = 0xff;
    newer[24..].fill(0xa5);
    assert_eq!(ControlState::decode(&newer), Some(observed));
}

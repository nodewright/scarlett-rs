use audio_proto::setter::{Control, ControlCmd, StreamTuning};

#[test]
fn ordinary_control_input_has_no_msd_operation() {
    let direct = [3, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(
        ControlCmd::decode(&direct),
        Some((Control::DirectMonitor, true)),
        "decode v1 direct monitor independently of capability bit positions"
    );
    assert_eq!(
        ControlCmd::new(Control::DirectMonitor, true).as_bytes(),
        direct
    );
    let mut msd = direct;
    msd[0] = 4;
    assert_eq!(ControlCmd::decode(&msd), None);
}

#[test]
fn tuning_input_uses_the_approved_depth_for_every_packing() {
    for packing in [1_u8, 2, 4] {
        for depth in [4_u8, 5, 6] {
            let bytes = [packing, 0, 0, 0, depth, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            let pair = (u32::from(packing), u32::from(depth));
            assert_eq!(
                StreamTuning::decode(&bytes),
                Some(pair),
                "accept every v1 packing/depth pair"
            );
            assert_eq!(StreamTuning::new(pair.0, pair.1).unwrap().as_bytes(), bytes);
        }
    }
}

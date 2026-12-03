use audio_proto::setter::{Control, ControlCmd, StreamTuning};

fn words(first: u32, second: u32) -> [u8; 16] {
    let mut bytes = [0; 16];
    bytes[..4].copy_from_slice(&first.to_le_bytes());
    bytes[4..8].copy_from_slice(&second.to_le_bytes());
    bytes
}

#[test]
fn ordinary_controls_use_exact_ids_and_values() {
    for (id, control) in [
        (1, Control::Air),
        (2, Control::Inst),
        (3, Control::DirectMonitor),
    ] {
        for enabled in [false, true] {
            let bytes = words(id, u32::from(enabled));
            assert_eq!(ControlCmd::new(control, enabled).as_bytes(), bytes);
            assert_eq!(ControlCmd::decode(&bytes), Some((control, enabled)));
        }
    }
    for (id, value) in [(0, 0), (4, 1), (257, 0), (1, 2), (2, 256), (3, u32::MAX)] {
        assert_eq!(ControlCmd::decode(&words(id, value)), None);
    }
}

#[test]
fn depth_is_neither_automatic_nor_truncated() {
    for (packing, depth) in [
        (0, 4),
        (3, 5),
        (8, 6),
        (257, 4),
        (1, 0),
        (2, 3),
        (4, 7),
        (1, 260),
        (u32::MAX, u32::MAX),
    ] {
        assert!(StreamTuning::new(packing, depth).is_none());
        assert_eq!(StreamTuning::decode(&words(packing, depth)), None);
    }
}

#[test]
fn setters_reject_wrong_extents_and_each_reserved_byte() {
    let control = words(1, 1);
    let tuning = words(2, 5);
    for len in 0..=24 {
        if len != 16 {
            let mut buffer = [0; 24];
            buffer[..16].copy_from_slice(&control);
            assert_eq!(ControlCmd::decode(&buffer[..len]), None);
            buffer[..16].copy_from_slice(&tuning);
            assert_eq!(StreamTuning::decode(&buffer[..len]), None);
        }
    }
    for offset in 8..16 {
        let mut bad = control;
        bad[offset] = 0x80;
        assert_eq!(ControlCmd::decode(&bad), None);
        let mut bad = tuning;
        bad[offset] = 0x80;
        assert_eq!(StreamTuning::decode(&bad), None);
    }
}

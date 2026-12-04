use audio_core::{SoloProbeConfiguration, SoloStreamClock, solo_probe_configuration};

const SOLO: &[u8; 271] = include_bytes!("fixtures/solo-0645-config.bin");
const IDS: (u16, u16) = (0x1235, 0x8211);

fn resolve(bytes: &[u8]) -> Option<SoloProbeConfiguration> {
    solo_probe_configuration(IDS, true, (0, 0), bytes)
}

fn insert(bytes: &mut Vec<u8>, at: usize, descriptor: &[u8]) {
    bytes.splice(at..at, descriptor.iter().copied());
    let length = u16::try_from(bytes.len()).unwrap().to_le_bytes();
    bytes[2..4].copy_from_slice(&length);
}

#[test]
fn only_the_matched_high_speed_audio_control_callback_gets_probe_targets() {
    for (ids, high, callback) in [
        ((0x1234, IDS.1), true, (0, 0)),
        ((IDS.0, 0x8210), true, (0, 0)),
        (IDS, false, (0, 0)),
        (IDS, true, (0, 1)),
        (IDS, true, (1, 0)),
        (IDS, true, (2, 1)),
        (IDS, true, (3, 0)),
    ] {
        assert_eq!(
            solo_probe_configuration(ids, high, callback, SOLO),
            None,
            "probe targets require the matched Solo AudioControl callback"
        );
    }
}

#[test]
fn both_idle_settings_must_be_endpoint_free_uac2_streams() {
    for at in [145, 200] {
        for field in [4, 5, 6, 7] {
            let mut bad = *SOLO;
            bad[at + field] ^= 1;
            assert_eq!(
                resolve(&bad),
                None,
                "both idle interfaces must declare zero endpoints and UAC2 streaming"
            );
        }
        let mut hidden = SOLO.to_vec();
        insert(&mut hidden, at + 9, &[7, 5, 0x82, 3, 64, 0, 1]);
        assert_eq!(
            resolve(&hidden),
            None,
            "an idle interface cannot own an endpoint"
        );

        let mut duplicate = SOLO.to_vec();
        insert(&mut duplicate, at, &SOLO[at..at + 9]);
        assert_eq!(resolve(&duplicate), None);
        let mut absent = *SOLO;
        absent[at + 3] = 2;
        assert_eq!(resolve(&absent), None);
    }
}

#[test]
fn resolve_each_clock_and_the_vendor_interface_from_the_same_configuration() {
    let clock = SoloStreamClock {
        control_interface: 0,
        source_id: 0x29,
        source_controls: 7,
    };
    let expected = SoloProbeConfiguration {
        playback_clock: clock,
        capture_clock: clock,
        vendor_interface: 3,
    };
    assert_eq!(resolve(SOLO), Some(expected));

    // A different interface at 3 moves the vendor target to 4. Capture
    // follows its own selector/source in the same AudioControl block.
    let mut moved = SOLO.to_vec();
    moved[257] = 4;
    moved[4] = 5;
    insert(&mut moved, 255, &[9, 4, 3, 0, 0, 0xfe, 0, 0, 0]);
    insert(
        &mut moved,
        145,
        &[
            8, 0x24, 10, 0x31, 3, 1, 0, 0, 8, 0x24, 11, 0x32, 1, 0x31, 0, 0,
        ],
    );
    moved[32] += 16;
    moved[141] = 0x32;
    assert_eq!(
        resolve(&moved),
        Some(SoloProbeConfiguration {
            capture_clock: SoloStreamClock {
                source_id: 0x31,
                source_controls: 1,
                ..clock
            },
            vendor_interface: 4,
            ..expected
        })
    );

    // Descriptor order is not the selected altsetting. Put playback alt 0
    // after alt 1; bytes inside an opaque descriptor are not endpoints.
    let mut reordered = SOLO.to_vec();
    reordered[145..200].rotate_left(9);
    insert(&mut reordered, 200, &[9, 0x25, 7, 5, 0x82, 3, 64, 0, 1]);
    assert_eq!(resolve(&reordered), Some(expected));

    for at in [40, 166, 221, 184, 238, 266] {
        let mut bad = *SOLO;
        bad[at] ^= 1;
        assert_eq!(resolve(&bad), None, "reject incomplete targets at {at}");
    }
    let mut tail = SOLO.to_vec();
    insert(&mut tail, SOLO.len(), &[8, 5]);
    assert_eq!(resolve(&tail), None);
}

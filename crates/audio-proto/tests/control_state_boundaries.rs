use audio_proto::control_state::{ControlReadback, ControlState};

#[test]
fn v1_control_extent_is_independent_of_device_info() {
    let reply = ControlState::new(ControlReadback::default());
    let mut buffer = [0; 64];
    buffer[..32].copy_from_slice(reply.as_bytes());
    for len in 0..32 {
        assert!(ControlState::decode(&buffer[..len]).is_none());
    }
    for defined in [0_u32, 23, 24, 25, 32, 33, 48, 64, u32::MAX] {
        buffer[8..12].copy_from_slice(&defined.to_le_bytes());
        assert_eq!(
            ControlState::decode(&buffer).is_some(),
            (24..=32).contains(&defined)
        );
    }
    buffer[8..12].copy_from_slice(&24_u32.to_le_bytes());
    for (offset, value) in [(0, 0), (6, 0), (6, 2), (7, 1)] {
        let mut bad = buffer;
        bad[offset] = value;
        assert!(ControlState::decode(&bad).is_none());
    }
}

#[test]
fn each_readback_is_independently_available_off_or_on() {
    let states = [None, Some(false), Some(true)];
    for air_enabled in states {
        for inst_enabled in states {
            for direct_monitor_enabled in states {
                for msd_disabled in states {
                    let state = ControlReadback {
                        air_enabled,
                        inst_enabled,
                        direct_monitor_enabled,
                        msd_disabled,
                    };
                    let wire = ControlState::new(state);
                    assert_eq!(wire.as_bytes().len(), 32);
                    assert_eq!(ControlState::decode(wire.as_bytes()), Some(state));
                }
            }
        }
    }
}

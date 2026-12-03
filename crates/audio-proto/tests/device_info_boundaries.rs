use audio_proto::{
    DeviceCaps,
    device_info::{DeviceInfo, Transport},
};

#[test]
fn v1_ioctl_extent_is_fixed_even_in_a_larger_buffer() {
    let reply = DeviceInfo::new(Transport::Pcie, DeviceCaps(0), None, Some(0));
    let mut buffer = [0; 80];
    buffer[..64].copy_from_slice(reply.as_bytes());
    for len in 0..64 {
        assert!(DeviceInfo::decode(&buffer[..len]).is_none());
    }
    for defined in [0_u32, 47, 48, 49, 64, 65, 80, u32::MAX] {
        buffer[8..12].copy_from_slice(&defined.to_le_bytes());
        assert_eq!(
            DeviceInfo::decode(&buffer).is_some(),
            (48..=64).contains(&defined)
        );
    }
    buffer[8..12].copy_from_slice(&48_u32.to_le_bytes());
    for (offset, value) in [(0, 0), (6, 0), (6, 2), (7, 1)] {
        let mut bad = buffer;
        bad[offset] = value;
        assert!(DeviceInfo::decode(&bad).is_none());
    }
}

#[test]
fn absent_observations_are_not_synthetic_zeroes() {
    let none = Transport::Usb {
        ids: None,
        nr_packs: None,
    };
    for transport in [none, Transport::Pcie] {
        let wire = DeviceInfo::new(transport, DeviceCaps(0), None, Some(0));
        assert_eq!(wire.as_bytes()[20..44], [0; 24]);
        assert_eq!(wire.as_bytes()[44], 8);
        let view = DeviceInfo::decode(wire.as_bytes()).unwrap();
        assert_eq!(
            (view.usb_ids, view.nr_packs, view.rate_hz),
            (None, None, None)
        );
        assert_eq!(view.period_frames, Some(0));
    }
    // Unknown transport retains common fields; stale USB validity never
    // turns a non-USB transport into a USB attachment.
    let mut b = [0; 64];
    b.copy_from_slice(
        DeviceInfo::new(Transport::Pcie, DeviceCaps(1 << 63), Some(0), None).as_bytes(),
    );
    b[44] |= 5;
    b[20..24].fill(0xff);
    b[36] = 4;
    for kind in [2, 99] {
        b[16] = kind;
        let view = DeviceInfo::decode(&b).unwrap();
        assert_eq!(view.transport, u32::from(kind));
        assert_eq!(view.caps, DeviceCaps(1 << 63));
        assert_eq!(view.rate_hz, Some(0));
        assert_eq!(
            (view.usb_ids, view.nr_packs, view.period_frames),
            (None, None, None)
        );
    }
}

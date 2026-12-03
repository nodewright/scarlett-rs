use audio_proto::{
    DeviceCaps,
    device_info::{DeviceInfo, InfoFields, Transport},
};

// Written from the reviewed table, not derived from encoder constants.
const SOLO: [u8; 64] = [
    0x53, 0x52, 0x43, 0x53, 0, 0, 1, 0, 48, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0x35, 0x12, 0x11,
    0x82, 1, 0, 0, 0, 0, 0, 0, 0x80, 0x80, 0xbb, 0, 0, 4, 0, 0, 0, 32, 0, 0, 0, 15, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

#[test]
fn v1_device_info_is_an_initialized_fixed_reply() {
    let usb = Transport::Usb {
        ids: Some((0x1235, 0x8211)),
        nr_packs: Some(4),
    };
    let caps = DeviceCaps((1 << 63) | 1);
    let info = DeviceInfo::new(usb, caps, Some(48000), Some(32));
    assert_eq!(
        info.as_bytes(),
        SOLO,
        "encode the fixed v1 GET_INFO envelope"
    );
    let expected = InfoFields {
        transport: 1,
        usb_ids: Some((0x1235, 0x8211)),
        caps,
        rate_hz: Some(48000),
        nr_packs: Some(4),
        period_frames: Some(32),
    };
    assert_eq!(DeviceInfo::decode(&SOLO), Some(expected));
    let mut minor = SOLO;
    minor[4] = 9;
    minor[8] = 64;
    minor[15] = 0xff;
    minor[47] = 0xff;
    minor[48..].fill(0xa5);
    assert_eq!(DeviceInfo::decode(&minor), Some(expected));
}

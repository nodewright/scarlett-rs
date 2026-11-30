use audio_core::solo_control::{ConfigItem, ConfigRead};

// Derived from the pinned Linux v7.3 source in docs/planning/hardware-baseline.md.
const AIR_READ: [u8; 24] = [
    0, 0, 0x80, 0, 8, 0, 0x34, 0x12, 0, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 1, 0, 0, 0,
];
const AIR_ON: [u8; 17] = [0, 0, 0x80, 0, 1, 0, 0x34, 0x12, 0, 0, 0, 0, 0, 0, 0, 0, 1];
const READ: ConfigRead = ConfigRead {
    item: ConfigItem::Air,
    sequence: 0x1234,
};

#[test]
fn encodes_the_solo_configuration_reads() {
    for (item, offset) in [
        (ConfigItem::Air, 9),
        (ConfigItem::InputLevel, 8),
        (ConfigItem::DirectMonitor, 7),
        (ConfigItem::Msd, 4),
    ] {
        let mut expected = AIR_READ;
        expected[16] = offset;
        assert_eq!(
            ConfigRead { item, ..READ }.encode(),
            expected,
            "exact GET_DATA request"
        );
    }
}

#[test]
fn accepts_only_a_complete_matching_reply() {
    assert_eq!(
        READ.decode_reply(&AIR_ON),
        Some(1),
        "matching GET_DATA reply yields its byte"
    );
    for len in 0..AIR_ON.len() {
        assert_eq!(READ.decode_reply(&AIR_ON[..len]), None);
    }
    assert_eq!(READ.decode_reply(&[AIR_ON.as_slice(), &[0]].concat()), None);
    for i in 0..16 {
        let mut bad = AIR_ON;
        bad[i] ^= 1;
        assert_eq!(READ.decode_reply(&bad), None, "changed header byte {i}");
    }
    let mut reply = AIR_ON;
    reply[16] = 0xf1;
    assert_eq!(READ.decode_reply(&reply), Some(0xf1));
    // A normal read after wrap is not either of the initialization commands.
    reply[6..8].fill(0);
    assert_eq!(
        ConfigRead {
            sequence: 1,
            ..READ
        }
        .decode_reply(&reply),
        None
    );
}

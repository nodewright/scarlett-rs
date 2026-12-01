use audio_core::solo_control::{ConfigItem, ConfigRead};

const READ_SEQUENCE: u16 = 0x1234;
const WRITE_SEQUENCE: u16 = 0x5678;
const REPLY: [u8; 17] = [
    0, 0, 0x80, 0, 1, 0, 0x34, 0x12, 0, 0, 0, 0, 0, 0, 0, 0, 0xa4,
];

fn read(item: ConfigItem) -> ConfigRead {
    ConfigRead {
        item,
        sequence: READ_SEQUENCE,
    }
}

#[test]
fn encode_only_the_requested_switch_bit_after_matching_readback() {
    // SET_DATA, nine payload bytes, write sequence, zero status/pad,
    // register, one-byte count, and the complete read-modify-write byte.
    let air_on = [
        1, 0, 0x80, 0, 9, 0, 0x78, 0x56, 0, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 1, 0, 0, 0, 0xa5,
    ];
    assert_eq!(
        read(ConfigItem::Air).encode_packed_switch_write(0, &REPLY, WRITE_SEQUENCE, true),
        Some(air_on),
        "set Air without overwriting the other seven bits"
    );
    let mut level_reply = REPLY;
    level_reply[16] = 0xff;
    let mut line = air_on;
    line[16] = 8;
    line[24] = 0xfe;
    assert_eq!(
        read(ConfigItem::InputLevel).encode_packed_switch_write(
            0,
            &level_reply,
            WRITE_SEQUENCE,
            false
        ),
        Some(line)
    );
}

#[test]
fn require_a_successful_matching_packed_register_read() {
    let air = read(ConfigItem::Air);
    for i in 0..16 {
        let mut wrong = REPLY;
        wrong[i] ^= 1;
        assert_eq!(air.encode_packed_switch_write(0, &wrong, 0, true), None);
    }
    let mut long = REPLY.to_vec();
    long.push(0);
    for len in (0..17).chain([18]) {
        assert_eq!(
            air.encode_packed_switch_write(0, &long[..len], 0, false),
            None
        );
    }
    assert_eq!(air.encode_packed_switch_write(-1, &REPLY, 0, true), None);
    for item in [ConfigItem::DirectMonitor, ConfigItem::Msd] {
        assert_eq!(
            read(item).encode_packed_switch_write(0, &REPLY, 0, false),
            None
        );
    }

    // Ordinary reads at sequence 1 cannot use the initialization exception.
    let first = ConfigRead {
        item: ConfigItem::Air,
        sequence: 1,
    };
    let mut zero_sequence = REPLY;
    zero_sequence[6..8].fill(0);
    assert_eq!(
        first.encode_packed_switch_write(0, &zero_sequence, 2, false),
        None
    );
}

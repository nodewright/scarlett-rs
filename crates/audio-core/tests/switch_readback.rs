use audio_core::solo_control::{ConfigItem, ConfigRead};

fn reply(sequence: u16, value: u8) -> [u8; 17] {
    let [low, high] = sequence.to_le_bytes();
    [
        0, 0, 0x80, 0, 1, 0, low, high, 0, 0, 0, 0, 0, 0, 0, 0, value,
    ]
}

#[test]
fn interpret_each_switch_using_its_gen3a_register_width() {
    for item in [ConfigItem::Air, ConfigItem::InputLevel] {
        let read = ConfigRead {
            item,
            sequence: 0x1234,
        };
        assert_eq!(
            read.decode_switch(0, &reply(0x1234, 0xfe)),
            Some(false),
            "upper bits must not turn on the Solo's bit-sized switch"
        );
        assert_eq!(read.decode_switch(0, &reply(0x1234, 0x81)), Some(true));
    }
    for item in [ConfigItem::DirectMonitor, ConfigItem::Msd] {
        let read = ConfigRead {
            item,
            sequence: u16::MAX,
        };
        assert_eq!(read.decode_switch(0, &reply(u16::MAX, 0)), Some(false));
        assert_eq!(read.decode_switch(0, &reply(u16::MAX, 1)), Some(true));
        for value in [2, 0x81, 0xff] {
            let frame = reply(u16::MAX, value);
            assert_eq!(read.decode_switch(0, &frame), None);
            assert_eq!(read.decode_reply(&frame), Some(value));
        }
    }
}

#[test]
fn missing_failed_or_mismatched_msd_reads_supply_no_observation() {
    let read = ConfigRead {
        item: ConfigItem::Msd,
        sequence: 1,
    };
    let frame = reply(1, 1);
    for status in [-108, -71, 1] {
        assert_eq!(read.decode_switch(status, &frame), None);
    }
    for length in 0..frame.len() {
        assert_eq!(read.decode_switch(0, &frame[..length]), None);
    }
    let mut overlong = frame.to_vec();
    overlong.push(0);
    assert_eq!(read.decode_switch(0, &overlong), None);
    for index in 0..16 {
        let mut bad = frame;
        bad[index] ^= 1;
        assert_eq!(
            read.decode_switch(0, &bad),
            None,
            "invalid header byte {index}"
        );
    }
    assert_eq!(
        read.decode_switch(0, &frame),
        Some(true),
        "only the successful matching read supplies the MSD observation"
    );
}

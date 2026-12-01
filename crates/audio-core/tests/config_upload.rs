use audio_core::solo_control::{
    ConfigItem, ConfigRead, valid_set_data_reply, vendor_ep0::config_byte_write_setup,
};
use audio_core::solo_vendor_interface;

const REPLY: [u8; 16] = [1, 0, 0x80, 0, 0, 0, 0x78, 0x56, 0, 0, 0, 0, 0, 0, 0, 0];

#[test]
fn address_the_complete_packed_write_and_its_framed_reply() {
    let interface = solo_vendor_interface(include_bytes!("fixtures/solo-0645-config.bin")).unwrap();
    let read = ConfigRead {
        item: ConfigItem::Air,
        sequence: 0x1234,
    };
    let prior = [0, 0, 128, 0, 1, 0, 0x34, 0x12, 0, 0, 0, 0, 0, 0, 0, 0, 0xa4];
    let frame = read
        .encode_packed_switch_write(0, &prior, 0x5678, true)
        .unwrap();
    let setup = config_byte_write_setup(interface);
    assert_eq!(
        setup.send,
        [0x21, 2, 0, 0, 3, 0, 25, 0],
        "send the entire one-byte SET_DATA frame to the resolved vendor interface"
    );
    assert_eq!(setup.receive, [0xa1, 3, 0, 0, 3, 0, 16, 0]);
    assert_eq!(usize::from(setup.send[6]), frame.len());
    assert_eq!(usize::from(setup.receive[6]), REPLY.len());
    assert!(valid_set_data_reply(0x5678, 0, &REPLY));
    let alternate = config_byte_write_setup(0xfe);
    assert_eq!(alternate.send, [0x21, 2, 0, 0, 0xfe, 0, 25, 0]);
    assert_eq!(alternate.receive, [0xa1, 3, 0, 0, 0xfe, 0, 16, 0]);
}

#[test]
fn require_the_write_sequence_and_a_successful_empty_payload_reply() {
    assert!(
        valid_set_data_reply(0x5678, 0, &REPLY),
        "accept the exact empty-payload SET_DATA reply"
    );
    for i in 0..16 {
        let mut wrong = REPLY;
        wrong[i] ^= 1;
        assert!(!valid_set_data_reply(0x5678, 0, &wrong));
    }
    assert!(!valid_set_data_reply(0x1234, 0, &REPLY));
    assert!(!valid_set_data_reply(0x5678, -1, &REPLY));
    let mut extended = REPLY.to_vec();
    extended.push(0);
    for len in (0..16).chain([17]) {
        assert!(!valid_set_data_reply(0x5678, 0, &extended[..len]));
    }
    let mut zero_sequence = REPLY;
    zero_sequence[6..8].fill(0);
    assert!(valid_set_data_reply(0, 0, &zero_sequence));
    assert!(!valid_set_data_reply(1, 0, &zero_sequence));
    assert!(!valid_set_data_reply(0x5678, 0, &[1, 0, 0, 0, 0, 0, 0, 0]));
}

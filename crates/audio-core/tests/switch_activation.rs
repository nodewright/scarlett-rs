use audio_core::solo_control::{
    ConfigItem, valid_switch_activation_reply, vendor_ep0::switch_activation_setup,
};

const UPLOAD_REPLY: [u8; 16] = [1, 0, 0x80, 0, 0, 0, 0x34, 0x12, 0, 0, 0, 0, 0, 0, 0, 0];
const ACTIVATION_REPLY: [u8; 16] = [2, 0, 0x80, 0, 0, 0, 0x78, 0x56, 0, 0, 0, 0, 0, 0, 0, 0];

#[test]
fn activate_only_the_uploaded_solo_switch() {
    for (item, code) in [
        (ConfigItem::Air, 8),
        (ConfigItem::InputLevel, 7),
        (ConfigItem::DirectMonitor, 4),
    ] {
        let frame = [
            2, 0, 0x80, 0, 4, 0, 0x78, 0x56, 0, 0, 0, 0, 0, 0, 0, 0, code, 0, 0, 0,
        ];
        assert_eq!(
            item.encode_switch_activation(0x1234, 0, &UPLOAD_REPLY, 0x5678),
            Some(frame),
            "encode the item-specific activation after the matching upload"
        );
    }
    assert_eq!(
        ConfigItem::Msd.encode_switch_activation(0x1234, 0, &UPLOAD_REPLY, 0x5678),
        None
    );
    for (seq, status, reply) in [
        (0x1235, 0, &UPLOAD_REPLY[..]),
        (0x1234, -1, &UPLOAD_REPLY[..]),
        (0x1234, 0, &UPLOAD_REPLY[..15]),
        (0x1234, 0, &[1, 0, 0, 0, 0, 0, 0, 0][..]),
        (0x5678, 0, &ACTIVATION_REPLY[..]),
    ] {
        assert_eq!(
            ConfigItem::Air.encode_switch_activation(seq, status, reply, 0x5678),
            None
        );
    }
}

#[test]
fn address_the_complete_activation_frame_and_reply() {
    for interface in [3, 0xfe] {
        let setup = switch_activation_setup(interface);
        assert_eq!(
            setup.send,
            [0x21, 2, 0, 0, interface, 0, 20, 0],
            "send exactly the activation header and its four-byte code"
        );
        assert_eq!(setup.receive, [0xa1, 3, 0, 0, interface, 0, 16, 0]);
    }
}

#[test]
fn require_the_activation_sequence_and_successful_data_command_reply() {
    assert!(
        valid_switch_activation_reply(0x5678, 0, &ACTIVATION_REPLY),
        "accept the exact empty-payload DATA_CMD reply"
    );
    assert!(!valid_switch_activation_reply(0x1234, 0, &UPLOAD_REPLY));
    assert!(!valid_switch_activation_reply(0x1234, 0, &ACTIVATION_REPLY));
    assert!(!valid_switch_activation_reply(
        0x5678,
        -1,
        &ACTIVATION_REPLY
    ));
    let mut extended = ACTIVATION_REPLY.to_vec();
    extended.push(0);
    for len in (0..16).chain([17]) {
        assert!(!valid_switch_activation_reply(0x5678, 0, &extended[..len]));
    }
    for i in 0..16 {
        let mut wrong = ACTIVATION_REPLY;
        wrong[i] ^= 1;
        assert!(!valid_switch_activation_reply(0x5678, 0, &wrong));
    }
    let mut zero = ACTIVATION_REPLY;
    zero[6..8].fill(0);
    assert!(valid_switch_activation_reply(0, 0, &zero));
    assert!(!valid_switch_activation_reply(1, 0, &zero));
}

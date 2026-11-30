use audio_core::solo_control::{
    ConfigItem, ConfigRead, INIT_1_REQUEST, INIT_2_REQUEST, decode_init_2_firmware_version,
    valid_init_1_reply,
    vendor_ep0::{ReadCommand, initial_read_setup},
};

fn data_length(setup: [u8; 8]) -> usize {
    usize::from(u16::from_le_bytes([setup[6], setup[7]]))
}

#[test]
fn initialization_starts_with_an_unframed_interface_read() {
    assert_eq!(
        initial_read_setup(3),
        [0xa1, 0, 0, 0, 3, 0, 24, 0],
        "request the initial 24 raw bytes on the vendor interface"
    );
    assert_eq!(initial_read_setup(0xfe), [0xa1, 0, 0, 0, 0xfe, 0, 24, 0]);
}

#[test]
fn framed_setups_cover_the_entire_request_and_its_own_reply() {
    for (command, sent, received) in [
        (ReadCommand::Init1, 16, 16),
        (ReadCommand::Init2, 16, 100),
        (ReadCommand::ConfigByte, 24, 17),
    ] {
        for interface in [3, 0xfe] {
            let setup = command.setup(interface);
            assert_eq!(
                setup.send,
                [0x21, 2, 0, 0, interface, 0, sent, 0],
                "send the whole command frame as a class/interface OUT request"
            );
            assert_eq!(
                setup.receive,
                [0xa1, 3, 0, 0, interface, 0, received, 0],
                "read the matching header plus payload after its ACK"
            );
        }
    }
}

#[test]
fn transfer_lengths_agree_with_the_message_codecs() {
    let init1 = ReadCommand::Init1.setup(3);
    assert_eq!(data_length(init1.send), INIT_1_REQUEST.len());
    assert!(valid_init_1_reply(&vec![0; data_length(init1.receive)]));

    let init2 = ReadCommand::Init2.setup(3);
    assert_eq!(data_length(init2.send), INIT_2_REQUEST.len());
    let mut firmware = vec![0; data_length(init2.receive)];
    firmware[..16].copy_from_slice(&INIT_2_REQUEST);
    firmware[4] = 84;
    firmware[24..28].copy_from_slice(&0x0102_0304u32.to_le_bytes());
    assert_eq!(decode_init_2_firmware_version(&firmware), Some(0x0102_0304));

    let config = ReadCommand::ConfigByte.setup(3);
    let read = ConfigRead {
        item: ConfigItem::Air,
        sequence: 0xff01,
    };
    let request = read.encode();
    assert_eq!(data_length(config.send), request.len());
    let mut response = vec![0; data_length(config.receive)];
    response[..16].copy_from_slice(&request[..16]);
    response[4] = 1;
    response[16] = 0x7f;
    assert_eq!(read.decode_reply(&response), Some(0x7f));
}

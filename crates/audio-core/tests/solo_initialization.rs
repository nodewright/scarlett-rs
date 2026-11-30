use audio_core::solo_control::{INIT_2_REQUEST, decode_init_2_firmware_version};

#[test]
fn init_2_request_has_no_payload_and_uses_sequence_one() {
    assert_eq!(
        INIT_2_REQUEST,
        [2, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        "exact Solo INIT_2 request"
    );
}

#[test]
fn firmware_version_requires_a_complete_init_2_reply() {
    // Source-derived header; distinct synthetic payload bytes detect a wrong offset or byte order.
    let mut reply = [0xa5; 100];
    reply[..16].copy_from_slice(&[2, 0, 0, 0, 84, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    reply[24..28].copy_from_slice(&[0x78, 0x56, 0x34, 0xf2]);
    let expected = Some(0xf234_5678);
    assert_eq!(
        decode_init_2_firmware_version(&reply),
        expected,
        "valid INIT_2 reply yields its firmware version"
    );
    reply[6] = 0; // tolerated only during initialization
    assert_eq!(decode_init_2_firmware_version(&reply), expected);
    for len in 0..reply.len() {
        assert_eq!(decode_init_2_firmware_version(&reply[..len]), None);
    }
    assert_eq!(
        decode_init_2_firmware_version(&[reply.as_slice(), &[0]].concat()),
        None
    );
    for index in 0..16 {
        let mut bad = reply;
        bad[index] ^= 0x80;
        assert_eq!(decode_init_2_firmware_version(&bad), None, "byte {index}");
    }
}

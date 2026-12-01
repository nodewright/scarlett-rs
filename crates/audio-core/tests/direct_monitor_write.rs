use audio_core::solo_control::{encode_direct_monitor_write, vendor_ep0::config_byte_write_setup};

#[test]
fn encode_solo_direct_monitor_as_a_complete_boolean_byte() {
    // Source-derived SET_DATA example: Direct Monitor on at sequence 0x1234.
    let on = encode_direct_monitor_write(0x1234, true);
    assert_eq!(
        on,
        [
            1, 0, 0x80, 0, 9, 0, 0x34, 0x12, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 1, 0, 0, 0, 1
        ],
        "write the Direct Monitor boolean to Solo register 0x07"
    );
    let off = encode_direct_monitor_write(0xffff, false);
    assert_eq!(
        off,
        [
            1, 0, 0x80, 0, 9, 0, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 1, 0, 0, 0, 0
        ]
    );
    let send = config_byte_write_setup(3).send;
    assert_eq!(
        usize::from(u16::from_le_bytes([send[6], send[7]])),
        on.len()
    );
}

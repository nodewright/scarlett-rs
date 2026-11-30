use audio_core::solo_control::{INIT_1_REQUEST, INIT_2_REQUEST, valid_init_1_reply};

#[test]
fn init_1_has_command_zero_and_sequence_one() {
    assert_eq!(
        INIT_1_REQUEST,
        [0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        "exact Solo INIT_1 request"
    );
}

#[test]
fn init_1_accepts_only_a_complete_success_header() {
    let echoed = [0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    assert!(
        valid_init_1_reply(&echoed),
        "complete INIT_1 echoed response"
    );
    assert!(valid_init_1_reply(&[0; 16])); // initialization-only sequence zero
    for len in 0..16 {
        assert!(!valid_init_1_reply(&echoed[..len]));
    }
    assert!(!valid_init_1_reply(&[0; 17]));
    assert!(!valid_init_1_reply(&INIT_2_REQUEST));
    for i in 0..16 {
        let mut invalid = echoed;
        invalid[i] ^= 2;
        assert!(!valid_init_1_reply(&invalid), "invalid header byte {i}");
    }
}

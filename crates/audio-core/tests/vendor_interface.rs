use audio_core::{
    solo_control::vendor_ep0::{ReadCommand, initial_read_setup},
    solo_vendor_interface,
};

const SOLO: &[u8; 271] = include_bytes!("fixtures/solo-0645-config.bin");
const VENDOR: usize = 255;
const ENDPOINT: usize = VENDOR + 9;
const OTHER: [u8; 9] = [9, 4, 4, 0, 0, 0xfe, 0, 0, 0];

fn insert(at: usize, extra: &[u8]) -> Vec<u8> {
    let mut bytes = SOLO.to_vec();
    bytes.splice(at..at, extra.iter().copied());
    let total = u16::try_from(bytes.len()).unwrap().to_le_bytes();
    bytes[2..4].copy_from_slice(&total);
    bytes
}

#[test]
fn resolve_the_vendor_target_and_use_its_number_for_ep0() {
    assert_eq!(
        solo_vendor_interface(SOLO),
        Some(3),
        "resolve the vendor interface that owns the stock interrupt IN endpoint"
    );
    // Keep interfaces 0–2 for audio; move the vendor interface behind another function.
    let mut moved = insert(VENDOR, &OTHER);
    moved[4] = 5;
    moved[VENDOR + 2] = 3;
    moved[VENDOR + OTHER.len() + 2] = 4;
    let number = solo_vendor_interface(&moved).unwrap();
    assert_eq!(number, 4);
    assert_eq!(initial_read_setup(number)[4..6], [4, 0]);
    let framed = ReadCommand::ConfigByte.setup(number);
    assert_eq!(framed.send[4..6], [4, 0]);
    assert_eq!(framed.receive[4..6], [4, 0]);
}

#[test]
fn the_same_default_altsetting_must_declare_and_own_the_endpoint() {
    for (offset, value) in [
        (VENDOR + 2, 1),
        (VENDOR + 3, 1),
        (VENDOR + 4, 2),
        (VENDOR + 5, 0xfe),
        (VENDOR + 6, 2),
        (VENDOR + 7, 0),
        (ENDPOINT + 1, 0x25),
        (ENDPOINT + 2, 3),
        (ENDPOINT + 3, 2),
        (ENDPOINT + 4, 8),
        (ENDPOINT + 5, 1),
        (ENDPOINT + 6, 2),
    ] {
        let mut bad = *SOLO;
        bad[offset] = value;
        assert_eq!(
            solo_vendor_interface(&bad),
            None,
            "descriptor byte {offset}"
        );
    }
    let mut foreign = insert(ENDPOINT, &OTHER);
    foreign[4] = 5;
    assert_eq!(solo_vendor_interface(&foreign), None);
    assert_eq!(
        solo_vendor_interface(&insert(ENDPOINT, &[9, 4, 3, 1, 1, 0xff, 1, 0x20, 0])),
        None
    );
    assert_eq!(
        solo_vendor_interface(&insert(ENDPOINT, &[8, 11, 4, 1, 0xff, 1, 0x20, 0])),
        None
    );
    assert_eq!(
        solo_vendor_interface(&insert(SOLO.len(), &SOLO[ENDPOINT..])),
        None
    );
    // A real opaque descriptor can contain endpoint-looking bytes in its payload.
    assert_eq!(
        solo_vendor_interface(&insert(ENDPOINT, &[9, 0x25, 7, 5, 0x83, 3, 64, 0, 1])),
        Some(3)
    );
}

#[test]
fn an_ambiguous_interface_or_bad_tail_invalidates_an_earlier_match() {
    let mut another = insert(SOLO.len(), &SOLO[VENDOR..]);
    another[4] = 5;
    another[SOLO.len() + 2] = 4;
    assert_eq!(solo_vendor_interface(&another), None);
    for at in [VENDOR, SOLO.len()] {
        let mut duplicate = insert(at, &OTHER);
        duplicate[at + 2] = 3;
        assert_eq!(solo_vendor_interface(&duplicate), None);
    }
    let mut missing = *SOLO;
    missing[4] = 5;
    assert_eq!(solo_vendor_interface(&missing), None);
    for extra in [
        &[0, 4][..],
        &[9, 4],
        &[2, 4],
        &[2, 5],
        &[2, 11],
        &[2, 2],
        &[0xff],
    ] {
        assert_eq!(solo_vendor_interface(&insert(SOLO.len(), extra)), None);
    }
    for length in 0..SOLO.len() {
        assert_eq!(solo_vendor_interface(&SOLO[..length]), None);
    }
}

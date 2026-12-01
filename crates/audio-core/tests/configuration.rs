use audio_core::{ConfigurationError, validate_solo_streaming_endpoints};

const STOCK: &[u8] = include_bytes!("fixtures/solo-0645-config.bin");
const PLAYBACK_ALT: [u8; 9] = [9, 4, 1, 1, 1, 1, 2, 0x20, 0];
const CAPTURE_ALT: [u8; 9] = [9, 4, 2, 1, 1, 1, 2, 0x20, 0];
const OUT: [u8; 7] = [7, 5, 1, 13, 200, 0, 1];
const IN: [u8; 7] = [7, 5, 129, 13, 200, 0, 1];
const GENERAL: [u8; 16] = [16, 0x24, 1, 2, 4, 1, 1, 0, 0, 0, 2, 0, 0, 0, 0, 15];
const TYPE_I: [u8; 6] = [6, 0x24, 2, 1, 4, 24];

// Give topology tests a supported format so a bad endpoint/interface is the
// reason for rejection. Format tests below build their descriptors explicitly.
fn with_format(interface: &[u8]) -> Vec<u8> {
    [interface, &GENERAL, &TYPE_I].concat()
}

fn configuration(descriptors: &[&[u8]]) -> Vec<u8> {
    let mut bytes = vec![9, 2, 0, 0, 2, 1, 0, 0x80, 50];
    for descriptor in descriptors {
        bytes.extend_from_slice(descriptor);
    }
    let length = u16::try_from(bytes.len()).unwrap().to_le_bytes();
    bytes[2..4].copy_from_slice(&length);
    bytes
}

#[test]
fn accepts_the_stock_configuration_and_adjacent_descriptors_in_either_order() {
    assert_eq!(STOCK.len(), 271);
    for bytes in [
        STOCK,
        &configuration(&[
            &with_format(&PLAYBACK_ALT),
            &OUT,
            &with_format(&CAPTURE_ALT),
            &IN,
        ]),
        &configuration(&[
            &with_format(&CAPTURE_ALT),
            &IN,
            &with_format(&PLAYBACK_ALT),
            &OUT,
        ]),
    ] {
        assert_eq!(validate_solo_streaming_endpoints(bytes), Ok(()));
    }
}

#[test]
fn rejects_bad_envelopes_and_checks_framing_even_after_both_endpoints() {
    for end in 0..STOCK.len() {
        assert_eq!(
            validate_solo_streaming_endpoints(&STOCK[..end]),
            Err(ConfigurationError::Malformed)
        );
    }
    for tail in [
        &[0, 0x25][..],
        &[1, 0x25],
        &[3, 0x25],
        &[9],
        &[2, 4],
        &[2, 5],
        &[9, 2, 9, 0, 0, 1, 0, 128, 0],
    ] {
        let bytes = configuration(&[
            &with_format(&PLAYBACK_ALT),
            &OUT,
            &with_format(&CAPTURE_ALT),
            &IN,
            tail,
        ]);
        assert_eq!(
            validate_solo_streaming_endpoints(&bytes),
            Err(ConfigurationError::Malformed),
            "tail {tail:?}"
        );
    }
    for index in [0, 1, 2, 3] {
        let mut bytes = STOCK.to_vec();
        bytes[index] ^= 1;
        assert_eq!(
            validate_solo_streaming_endpoints(&bytes),
            Err(ConfigurationError::Malformed)
        );
    }
}

#[test]
fn requires_the_correct_interface_altsetting_class_and_direction() {
    for index in [2, 3, 4, 5, 6, 7] {
        let mut wrong = PLAYBACK_ALT;
        wrong[index] ^= 1;
        let bytes = configuration(&[&with_format(&wrong), &OUT, &with_format(&CAPTURE_ALT), &IN]);
        assert_eq!(
            validate_solo_streaming_endpoints(&bytes),
            Err(ConfigurationError::UnsupportedStreams),
        );
    }

    let mut idle = PLAYBACK_ALT;
    idle[3] = 0;
    idle[4] = 0;
    // Each new interface descriptor replaces the previous scope.
    let bytes = configuration(&[
        &with_format(&PLAYBACK_ALT),
        &idle,
        &OUT,
        &with_format(&CAPTURE_ALT),
        &IN,
    ]);
    assert!(validate_solo_streaming_endpoints(&bytes).is_err());
    let swapped = configuration(&[
        &with_format(&PLAYBACK_ALT),
        &IN,
        &with_format(&CAPTURE_ALT),
        &OUT,
    ]);
    assert!(validate_solo_streaming_endpoints(&swapped).is_err());
}

#[test]
fn ignores_endpoint_shaped_payloads_and_rejects_ambiguous_streams() {
    let embedded = [&[9, 0x24][..], &OUT].concat();
    let no_playback = configuration(&[
        &with_format(&PLAYBACK_ALT),
        &embedded,
        &with_format(&CAPTURE_ALT),
        &IN,
    ]);
    assert!(validate_solo_streaming_endpoints(&no_playback).is_err());

    for bytes in [
        configuration(&[
            &with_format(&PLAYBACK_ALT),
            &OUT,
            &OUT,
            &with_format(&CAPTURE_ALT),
            &IN,
        ]),
        configuration(&[
            &PLAYBACK_ALT,
            &with_format(&PLAYBACK_ALT),
            &OUT,
            &with_format(&CAPTURE_ALT),
            &IN,
        ]),
        configuration(&[
            &with_format(&PLAYBACK_ALT),
            &OUT,
            &with_format(&CAPTURE_ALT),
        ]),
    ] {
        assert!(validate_solo_streaming_endpoints(&bytes).is_err());
    }
}

#[test]
fn checks_the_full_16_bit_envelope_without_narrowing_the_slice_length() {
    let mut bytes = configuration(&[
        &with_format(&PLAYBACK_ALT),
        &OUT,
        &with_format(&CAPTURE_ALT),
        &IN,
    ]);
    let padding = (usize::from(u16::MAX) - bytes.len()) / 2;
    bytes.extend([2, 0x25].repeat(padding));
    assert_eq!(bytes.len(), usize::from(u16::MAX));
    bytes[2..4].copy_from_slice(&u16::MAX.to_le_bytes());
    assert_eq!(validate_solo_streaming_endpoints(&bytes), Ok(()));

    // The low 16 bits still agree, but this is no longer one configuration.
    bytes.extend([2, 0x25].repeat(32768));
    assert_eq!(
        validate_solo_streaming_endpoints(&bytes),
        Err(ConfigurationError::Malformed)
    );
}

#[test]
fn rejects_incompatible_format_fields_in_either_stock_altsetting() {
    // AS_GENERAL and FORMAT_TYPE offsets in the captured 271-byte configuration.
    for general in [163, 218] {
        let format = general + GENERAL.len();
        assert_eq!(&STOCK[general..general + 3], &GENERAL[..3]);
        assert_eq!(&STOCK[format..format + 6], &TYPE_I);
        for (offset, wrong) in [
            (general + 5, 2), // format type
            (general + 6, 0), // no PCM
            (general + 6, 3), // ambiguous formats
            (general + 7, 1),
            (general + 8, 1),
            (general + 9, 1),
            (general + 10, 1), // mono
            (format + 3, 3),
            (format + 4, 3),
            (format + 5, 32),
        ] {
            let mut bytes = STOCK.to_vec();
            bytes[offset] = wrong;
            assert_eq!(
                validate_solo_streaming_endpoints(&bytes),
                Err(ConfigurationError::UnsupportedStreams),
                "incompatible Solo format at offset {offset}"
            );
        }
    }
}

#[test]
fn requires_one_of_each_format_declaration_in_the_same_scope() {
    let idle = [9, 4, 1, 0, 0, 1, 2, 0x20, 0];
    let embedded = [&[9, 0x24, 0x7f][..], &TYPE_I].concat();
    let complete = with_format(&PLAYBACK_ALT);
    for descriptors in [
        &[&PLAYBACK_ALT[..], &OUT][..],
        &[&PLAYBACK_ALT, &GENERAL, &embedded, &OUT],
        &[&idle, &GENERAL, &PLAYBACK_ALT, &TYPE_I, &OUT],
        &[&PLAYBACK_ALT, &GENERAL, &OUT, &idle, &TYPE_I],
        &[&complete, &GENERAL, &OUT],
        &[&complete, &OUT, &TYPE_I],
    ] {
        let bytes = configuration(&[&descriptors.concat(), &with_format(&CAPTURE_ALT), &IN]);
        assert_eq!(
            validate_solo_streaming_endpoints(&bytes),
            Err(ConfigurationError::UnsupportedStreams)
        );
    }
}

#[test]
fn an_association_ends_the_previous_stream_scope() {
    let association = [8, 11, 3, 1, 0xff, 1, 0x20, 0];
    for (alt, endpoint, peer_alt, peer_endpoint) in [
        (&PLAYBACK_ALT, &OUT, &CAPTURE_ALT, &IN),
        (&CAPTURE_ALT, &IN, &PLAYBACK_ALT, &OUT),
    ] {
        let peer = with_format(peer_alt);
        for interrupted in [
            [&alt[..], &GENERAL, &TYPE_I, &association, endpoint],
            [alt, endpoint, &TYPE_I, &association, &GENERAL],
            [alt, endpoint, &GENERAL, &association, &TYPE_I],
        ] {
            let bytes = configuration(&[&peer, peer_endpoint, &interrupted.concat()]);
            assert_eq!(
                validate_solo_streaming_endpoints(&bytes),
                Err(ConfigurationError::UnsupportedStreams),
                "declarations after an association cannot complete the previous stream"
            );
        }

        // Previously accepted declarations survive the boundary. An unowned
        // format cannot duplicate one, and the next interface opens its own scope.
        let bytes = configuration(&[
            &with_format(alt),
            endpoint,
            &association,
            &TYPE_I,
            &peer,
            peer_endpoint,
        ]);
        assert_eq!(validate_solo_streaming_endpoints(&bytes), Ok(()));
    }
}

#[test]
fn rejects_wrong_association_lengths_even_after_both_streams() {
    for malformed in [&[2, 11][..], &[9, 11, 3, 1, 0xff, 1, 0x20, 0, 0]] {
        let bytes = configuration(&[
            &with_format(&PLAYBACK_ALT),
            &OUT,
            &with_format(&CAPTURE_ALT),
            &IN,
            malformed,
        ]);
        assert_eq!(
            validate_solo_streaming_endpoints(&bytes),
            Err(ConfigurationError::Malformed),
            "an interface association descriptor must have eight bytes"
        );
    }
}

#[test]
fn rejects_malformed_format_descriptors_only_in_selected_streams() {
    for malformed in [
        &[2, 0x24][..],
        &[3, 0x24, 1],
        &[3, 0x24, 2],
        &[5, 0x24, 2, 1, 4],
    ] {
        let bytes = configuration(&[
            &with_format(&PLAYBACK_ALT),
            &OUT,
            &with_format(&CAPTURE_ALT),
            &IN,
            malformed,
        ]);
        assert_eq!(
            validate_solo_streaming_endpoints(&bytes),
            Err(ConfigurationError::Malformed)
        );
        let bytes = configuration(&[
            malformed,
            &with_format(&PLAYBACK_ALT),
            &OUT,
            &with_format(&CAPTURE_ALT),
            &IN,
        ]);
        assert_eq!(validate_solo_streaming_endpoints(&bytes), Ok(()));
    }
}

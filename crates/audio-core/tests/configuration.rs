use audio_core::{ConfigurationError, validate_solo_streaming_endpoints};

const STOCK: &[u8] = include_bytes!("fixtures/solo-0645-config.bin");
const PLAYBACK_ALT: [u8; 9] = [9, 4, 1, 1, 1, 1, 2, 0x20, 0];
const CAPTURE_ALT: [u8; 9] = [9, 4, 2, 1, 1, 1, 2, 0x20, 0];
const OUT: [u8; 7] = [7, 5, 1, 13, 200, 0, 1];
const IN: [u8; 7] = [7, 5, 129, 13, 200, 0, 1];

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
        &configuration(&[&PLAYBACK_ALT, &OUT, &CAPTURE_ALT, &IN]),
        &configuration(&[&CAPTURE_ALT, &IN, &PLAYBACK_ALT, &OUT]),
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
        let bytes = configuration(&[&PLAYBACK_ALT, &OUT, &CAPTURE_ALT, &IN, tail]);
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
        let bytes = configuration(&[&wrong, &OUT, &CAPTURE_ALT, &IN]);
        assert_eq!(
            validate_solo_streaming_endpoints(&bytes),
            Err(ConfigurationError::UnsupportedStreams),
        );
    }

    let mut idle = PLAYBACK_ALT;
    idle[3] = 0;
    idle[4] = 0;
    // Each new interface descriptor replaces the previous scope.
    let bytes = configuration(&[&PLAYBACK_ALT, &idle, &OUT, &CAPTURE_ALT, &IN]);
    assert!(validate_solo_streaming_endpoints(&bytes).is_err());
    let swapped = configuration(&[&PLAYBACK_ALT, &IN, &CAPTURE_ALT, &OUT]);
    assert!(validate_solo_streaming_endpoints(&swapped).is_err());
}

#[test]
fn ignores_endpoint_shaped_payloads_and_rejects_ambiguous_streams() {
    let embedded = [&[9, 0x24][..], &OUT].concat();
    let no_playback = configuration(&[&PLAYBACK_ALT, &embedded, &CAPTURE_ALT, &IN]);
    assert!(validate_solo_streaming_endpoints(&no_playback).is_err());

    for bytes in [
        configuration(&[&PLAYBACK_ALT, &OUT, &OUT, &CAPTURE_ALT, &IN]),
        configuration(&[&PLAYBACK_ALT, &PLAYBACK_ALT, &OUT, &CAPTURE_ALT, &IN]),
        configuration(&[&PLAYBACK_ALT, &OUT, &CAPTURE_ALT]),
    ] {
        assert!(validate_solo_streaming_endpoints(&bytes).is_err());
    }
}

#[test]
fn checks_the_full_16_bit_envelope_without_narrowing_the_slice_length() {
    let mut bytes = configuration(&[&PLAYBACK_ALT, &OUT, &CAPTURE_ALT, &IN]);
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

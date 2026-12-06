use audio_core::clock_exchange::{ClockReader, RateConfirmation};
use audio_core::{SoloEndpoint, SoloStreamClock, solo_configuration_clock};

struct Reads<'a> {
    frequency: Result<&'a [u8], u8>,
    validity: Result<&'a [u8], u8>,
    calls: Vec<[u8; 8]>,
}

impl ClockReader for Reads<'_> {
    type Error = u8;

    fn read(&mut self, setup: [u8; 8]) -> Result<&[u8], u8> {
        self.calls.push(setup);
        match setup[3] {
            1 => self.frequency,
            2 => self.validity,
            _ => panic!("unexpected clock selector"),
        }
    }
}

#[test]
fn matching_frequency_requires_its_advertised_validity() {
    let config = include_bytes!("fixtures/solo-0645-config.bin");
    let clock = solo_configuration_clock(config, SoloEndpoint::Playback).unwrap();
    let frequency = 48_000u32.to_le_bytes();
    for (reply, expected) in [
        (Ok(&[0x80][..]), Ok(RateConfirmation::Confirmed)),
        (Ok(&[0]), Ok(RateConfirmation::Invalid)),
        (Ok(&[]), Ok(RateConfirmation::Unavailable)),
        (Ok(&[1, 0]), Ok(RateConfirmation::Unavailable)),
        (Err(43), Err(43)),
    ] {
        let mut io = Reads {
            frequency: Ok(&frequency),
            validity: reply,
            calls: Vec::new(),
        };
        assert_eq!(
            clock.confirm_selected_rate(48_000, &mut io),
            expected,
            "confirm a matching reported rate with its independent validity reply"
        );
        assert_eq!(
            io.calls,
            [
                [0xa1, 1, 0, 1, 0, 0x29, 4, 0],
                [0xa1, 1, 0, 2, 0, 0x29, 1, 0]
            ]
        );
    }
}

#[test]
fn frequency_or_access_can_end_confirmation_before_validity() {
    let expected_rate = 96_000u32.to_le_bytes();
    let other = 88_200u32.to_le_bytes();
    for (id, controls, reply, expected, reads) in [
        (
            9,
            1,
            Ok(&expected_rate[..]),
            Ok(RateConfirmation::Confirmed),
            1,
        ),
        (9, 7, Ok(&other), Ok(RateConfirmation::Different(88_200)), 1),
        (9, 7, Ok(&[0; 4]), Ok(RateConfirmation::Unavailable), 1),
        (
            9,
            7,
            Ok(&expected_rate[..3]),
            Ok(RateConfirmation::Unavailable),
            1,
        ),
        (9, 7, Err(17), Err(17), 1),
        (9, 4, Err(17), Ok(RateConfirmation::Unavailable), 0),
        (0, 7, Err(17), Ok(RateConfirmation::Unavailable), 0),
    ] {
        let clock = SoloStreamClock {
            control_interface: 2,
            source_id: id,
            source_controls: controls,
        };
        let mut io = Reads {
            frequency: reply,
            validity: Err(99),
            calls: Vec::new(),
        };
        assert_eq!(clock.confirm_selected_rate(96_000, &mut io), expected);
        assert_eq!(
            io.calls.as_slice(),
            &[[0xa1, 1, 0, 1, 2, id, 4, 0]][..reads]
        );
    }
}

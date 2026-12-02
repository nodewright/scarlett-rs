use audio_core::clock_exchange::ClockReader;
use audio_core::{SoloEndpoint, SoloStreamClock, solo_configuration_clock};

struct Read<'a> {
    reply: Result<&'a [u8], u8>,
    setup: Option<[u8; 8]>,
}

impl<'a> Read<'a> {
    fn new(reply: Result<&'a [u8], u8>) -> Self {
        Self { reply, setup: None }
    }
}

impl ClockReader for Read<'_> {
    type Error = u8;

    fn read(&mut self, setup: [u8; 8]) -> Result<&[u8], u8> {
        assert!(
            self.setup.replace(setup).is_none(),
            "unexpected second read"
        );
        self.reply
    }
}

#[test]
fn current_rate_comes_from_one_frequency_read() {
    let stock = include_bytes!("fixtures/solo-0645-config.bin");
    let target = solo_configuration_clock(stock, SoloEndpoint::Playback).unwrap();
    for hz in [44_100u32, 48_000, 88_200, 96_000, 176_400, 192_000] {
        let bytes = hz.to_le_bytes();
        let mut io = Read::new(Ok(&bytes));
        assert_eq!(
            target.read_current_rate(&mut io),
            Ok(Some(hz)),
            "report the frequency from the matching CUR read"
        );
        assert_eq!(io.setup, Some([0xa1, 1, 0, 1, 0, 0x29, 4, 0]));
    }
    for reply in [
        &[][..],
        &[0, 0x77, 1],
        &[0, 0x77, 1, 0, 0],
        &64_000u32.to_le_bytes(),
    ] {
        let mut io = Read::new(Ok(reply));
        assert_eq!(target.read_current_rate(&mut io), Ok(None));
        assert!(io.setup.is_some());
    }
}

#[test]
fn validity_comes_from_one_validity_read() {
    let stock = include_bytes!("fixtures/solo-0645-config.bin");
    let target = solo_configuration_clock(stock, SoloEndpoint::Capture).unwrap();
    for (reply, expected) in [
        (&[0][..], Some(false)),
        (&[1], Some(true)),
        (&[0x80], Some(true)),
        (&[], None),
        (&[1, 0], None),
    ] {
        let mut io = Read::new(Ok(reply));
        assert_eq!(
            target.read_validity(&mut io),
            Ok(expected),
            "report the flag from the matching CUR read"
        );
        assert_eq!(io.setup, Some([0xa1, 1, 0, 2, 0, 0x29, 1, 0]));
    }
}

#[test]
fn each_read_requires_its_own_access_bit_and_returns_its_transport_error() {
    for (source_id, controls, frequency, validity) in [
        (0x52, 0x01, true, false),
        (0x52, 0x04, false, true),
        (0x52, 0xfa, false, false),
        (0x52, 0xff, true, true),
        (0, 0xff, false, false),
    ] {
        let clock = SoloStreamClock {
            control_interface: 7,
            source_id,
            source_controls: controls,
        };
        let mut io = Read::new(Err(17));
        assert_eq!(
            clock.read_current_rate(&mut io),
            if frequency { Err(17) } else { Ok(None) }
        );
        assert_eq!(
            io.setup,
            frequency.then_some([0xa1, 1, 0, 1, 7, source_id, 4, 0])
        );
        let mut io = Read::new(Err(42));
        assert_eq!(
            clock.read_validity(&mut io),
            if validity { Err(42) } else { Ok(None) }
        );
        assert_eq!(
            io.setup,
            validity.then_some([0xa1, 1, 0, 2, 7, source_id, 1, 0])
        );
    }
}

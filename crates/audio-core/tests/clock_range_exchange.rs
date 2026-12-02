use audio_core::clock_exchange::ClockReader;
use audio_core::{SoloEndpoint, SoloStreamClock, solo_configuration_clock};

const CLOCK: SoloStreamClock = SoloStreamClock {
    control_interface: 4,
    source_id: 0x52,
    source_controls: 1,
};

struct Recorder<'a> {
    count: Result<&'a [u8], u8>,
    table: Result<&'a [u8], u8>,
    setups: Vec<[u8; 8]>,
}

impl<'a> Recorder<'a> {
    fn new(count: &'a [u8], table: &'a [u8]) -> Self {
        Self {
            count: Ok(count),
            table: Ok(table),
            setups: Vec::new(),
        }
    }
}

impl ClockReader for Recorder<'_> {
    type Error = u8;

    fn read(&mut self, setup: [u8; 8]) -> Result<&[u8], u8> {
        self.setups.push(setup);
        match self.setups.len() {
            1 => self.count,
            2 => self.table,
            _ => panic!("unexpected third clock read"),
        }
    }
}

fn discrete_table(rates: &[u32]) -> Vec<u8> {
    let mut table = u16::try_from(rates.len()).unwrap().to_le_bytes().to_vec();
    for hz in rates {
        table.extend_from_slice(&hz.to_le_bytes());
        table.extend_from_slice(&hz.to_le_bytes());
        table.extend_from_slice(&0u32.to_le_bytes());
    }
    table
}

#[test]
fn read_the_matching_complete_table_on_the_resolved_clock() {
    let fixture = include_bytes!("fixtures/solo-0645-config.bin");
    let clock = solo_configuration_clock(fixture, SoloEndpoint::Playback).unwrap();
    let table = discrete_table(&[44_100, 48_000, 88_200, 96_000, 176_400, 192_000]);
    for (hz, supported) in [(96_000, true), (50_000, false)] {
        let mut io = Recorder::new(&[6, 0], &table);
        assert_eq!(
            clock.read_rate_support(hz, &mut io),
            Ok(Some(supported)),
            "only a complete table establishes clock rate support"
        );
        assert_eq!(
            io.setups,
            [
                [0xa1, 2, 0, 1, 0, 0x29, 2, 0],
                [0xa1, 2, 0, 1, 0, 0x29, 74, 0],
            ]
        );
    }
    let mut io = Recorder::new(&[1, 0], &table[..14]);
    assert_eq!(CLOCK.read_rate_support(44_100, &mut io), Ok(None));
    assert_eq!(
        io.setups,
        [
            [0xa1, 2, 0, 1, 4, 0x52, 2, 0],
            [0xa1, 2, 0, 1, 4, 0x52, 14, 0],
        ]
    );
}

#[test]
fn an_unreadable_source_or_bad_count_never_requests_a_table() {
    for clock in [
        SoloStreamClock {
            source_id: 0,
            ..CLOCK
        },
        SoloStreamClock {
            source_controls: 0xfe,
            ..CLOCK
        },
    ] {
        let mut io = Recorder::new(&[1, 0], &[]);
        assert_eq!(clock.read_rate_support(48_000, &mut io), Ok(None));
        assert_eq!(io.setups.len(), 0);
    }
    for count in [&[][..], &[1], &[1, 0, 0], &[0, 0], &[0x56, 0x15]] {
        let mut io = Recorder::new(count, &[]);
        assert_eq!(CLOCK.read_rate_support(48_000, &mut io), Ok(None));
        assert_eq!(io.setups, [[0xa1, 2, 0, 1, 4, 0x52, 2, 0]]);
    }
}

#[test]
fn distinguish_an_absent_rate_from_an_unusable_table() {
    let table = discrete_table(&[44_100, 96_000]);
    let mut io = Recorder::new(&[2, 0], &table);
    assert_eq!(CLOCK.read_rate_support(48_000, &mut io), Ok(Some(false)));
    let mut bad_last_row = table.clone();
    bad_last_row[22] = 1; // a discrete row must have zero resolution
    for bytes in [&table[..14], &table[..25], bad_last_row.as_slice()] {
        let mut io = Recorder::new(&[2, 0], bytes);
        assert_eq!(CLOCK.read_rate_support(44_100, &mut io), Ok(None));
        assert_eq!(io.setups.len(), 2);
    }

    // At the largest admitted count, both wLength bytes are significant.
    let mut io = Recorder::new(&[0x55, 0x15], &[]);
    assert_eq!(CLOCK.read_rate_support(44_100, &mut io), Ok(None));
    assert_eq!(io.setups[1], [0xa1, 2, 0, 1, 4, 0x52, 0xfe, 0xff]);
}

#[test]
fn return_the_first_read_error_without_retry() {
    for (count, table, expected, calls) in [(Err(7), Err(9), 7, 1), (Ok(&[1, 0][..]), Err(9), 9, 2)]
    {
        let mut io = Recorder {
            count,
            table,
            setups: Vec::new(),
        };
        assert_eq!(CLOCK.read_rate_support(96_000, &mut io), Err(expected));
        assert_eq!(io.setups.len(), calls);
    }
}

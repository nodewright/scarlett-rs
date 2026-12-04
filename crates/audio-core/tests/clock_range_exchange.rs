use audio_core::clock_exchange::{ClockReader, SoloPcmRates};
use audio_core::probe_claims::SoloInterfaceClaims;
use audio_core::probe_startup::SoloWithDuplexPcm;
use audio_core::{SoloEndpoint, SoloProbeConfiguration, SoloStreamClock, solo_configuration_clock};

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

fn private_pcm() -> SoloWithDuplexPcm<(), ()> {
    SoloWithDuplexPcm {
        interfaces: SoloInterfaceClaims {
            configuration: SoloProbeConfiguration {
                playback_clock: CLOCK,
                capture_clock: SoloStreamClock {
                    source_id: 0x31,
                    ..CLOCK
                },
                vendor_interface: 3,
            },
            playback: (),
            capture: (),
            vendor: (),
        },
        card: (),
        firmware: 0,
    }
}

#[test]
fn private_pcm_reads_one_complete_range_from_its_own_clock() {
    let pcm = private_pcm();
    let mut table = discrete_table(&[44_100, 64_000, 88_200]);
    // The final row spans 88.2 to 176.4 kHz in 44.1 kHz steps.
    table[30..34].copy_from_slice(&176_400u32.to_le_bytes());
    table[34..38].copy_from_slice(&44_100u32.to_le_bytes());
    for (direction, source, table, expected) in [
        (
            SoloEndpoint::Playback,
            0x52,
            table,
            vec![44_100, 88_200, 176_400],
        ),
        (
            SoloEndpoint::Capture,
            0x31,
            discrete_table(&[48_000, 96_000, 192_000]),
            vec![48_000, 96_000, 192_000],
        ),
    ] {
        let mut io = Recorder::new(&[3, 0], &table);
        let result = pcm.read_pcm_rates(direction, &mut io).unwrap();
        assert_eq!(
            result.as_ref().map(SoloPcmRates::as_slice),
            Some(expected.as_slice()),
            "private PCM rates must equal this clock's complete Solo intersection"
        );
        assert_eq!(
            io.setups,
            [
                [0xa1, 2, 0, 1, 4, source, 2, 0],
                [0xa1, 2, 0, 1, 4, source, 38, 0],
            ]
        );
    }
}

#[test]
fn a_valid_empty_pcm_rate_list_differs_from_an_unavailable_observation() {
    let mut pcm = private_pcm();
    let table = discrete_table(&[64_000]);
    let mut io = Recorder::new(&[1, 0], &table);
    let direction = SoloEndpoint::Capture;
    let empty = pcm.read_pcm_rates(direction, &mut io).unwrap().unwrap();
    assert_eq!(empty.as_slice(), []);
    let mut bad = discrete_table(&[48_000, 64_000]);
    bad[22] = 1;
    for (count, bytes, calls) in [
        (&[2, 0][..], &bad[..], 2),
        (&[2, 0], &table, 2),
        (&[0], &table, 1),
    ] {
        let mut io = Recorder::new(count, bytes);
        assert_eq!(pcm.read_pcm_rates(direction, &mut io), Ok(None));
        assert_eq!(io.setups.len(), calls);
    }
    for (count, expected, calls) in [(Err(7), 7, 1), (Ok(&[1, 0][..]), 9, 2)] {
        let mut io = Recorder {
            count,
            table: Err(9),
            setups: Vec::new(),
        };
        assert_eq!(pcm.read_pcm_rates(direction, &mut io), Err(expected));
        assert_eq!(io.setups.len(), calls);
    }
    pcm.interfaces.configuration.capture_clock.source_controls = 4;
    let mut io = Recorder::new(&[1, 0], &table);
    assert_eq!(pcm.read_pcm_rates(direction, &mut io), Ok(None));
    assert_eq!(io.setups.len(), 0);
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

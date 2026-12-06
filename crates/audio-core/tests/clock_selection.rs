use audio_core::clock_exchange::{ClockReader, ClockWriter, RateConfirmation, RateSelectionError};
use audio_core::solo_control::ClockFrequencyWrite;
use audio_core::{SoloEndpoint, SoloStreamClock, solo_configuration_clock};

const LOW: &[u8] = &48_000u32.to_le_bytes();
const HIGH: &[u8] = &96_000u32.to_le_bytes();

struct Exchange {
    first: Result<&'static [u8], i32>,
    write: Result<usize, i32>,
    after: Result<&'static [u8], i32>,
    validity: Result<&'static [u8], i32>,
    wire: String,
}

impl Exchange {
    fn new() -> Self {
        Self {
            first: Ok(LOW),
            write: Ok(4),
            after: Ok(HIGH),
            validity: Ok(&[1]),
            wire: String::new(),
        }
    }
}
impl ClockReader for Exchange {
    type Error = i32;
    fn read(&mut self, setup: [u8; 8]) -> Result<&[u8], i32> {
        match setup {
            [0xa1, 1, 0, 1, 0, 0x29, 4, 0] => {
                let reply = if self.wire.is_empty() {
                    self.first
                } else {
                    self.after
                };
                self.wire.push('R');
                reply
            }
            [0xa1, 1, 0, 2, 0, 0x29, 1, 0] => {
                self.wire.push('V');
                self.validity
            }
            _ => panic!("unexpected clock read {setup:?}"),
        }
    }
}
impl ClockWriter for Exchange {
    fn write_frequency(&mut self, request: ClockFrequencyWrite) -> Result<usize, i32> {
        assert_eq!(request.setup, [0x21, 1, 0, 1, 0, 0x29, 4, 0]);
        assert_eq!(request.data, 96_000u32.to_le_bytes());
        self.wire.push('W');
        self.write
    }
}
fn clock() -> SoloStreamClock {
    solo_configuration_clock(
        include_bytes!("fixtures/solo-0645-config.bin"),
        SoloEndpoint::Playback,
    )
    .unwrap()
}
#[test]
fn acknowledged_write_requires_a_fresh_rate_observation() {
    let mut io = Exchange {
        after: Ok(LOW),
        ..Exchange::new()
    };
    assert_eq!(
        clock().select_rate(96_000, true, &mut io),
        Ok(RateConfirmation::Different(48_000)),
        "an acknowledged write does not confirm the requested rate"
    );
    assert_eq!(io.wire, "RWR");
    // A later call on the same attachment must consult the device again.
    io.after = Ok(HIGH);
    assert_eq!(
        clock().select_rate(96_000, false, &mut io),
        Ok(RateConfirmation::Confirmed)
    );
    assert_eq!(io.wire, "RWRRV");
}
#[test]
fn only_an_exact_write_completion_permits_readback() {
    for count in [0, 1, 2, 3, 5, usize::MAX] {
        let mut io = Exchange {
            write: Ok(count),
            ..Exchange::new()
        };
        assert_eq!(
            clock().select_rate(96_000, true, &mut io),
            Err(RateSelectionError::InvalidWriteCount(count))
        );
        assert_eq!(io.wire, "RW");
    }
    for (mut io, expected, wire) in [
        (Exchange::new(), Ok(RateConfirmation::Confirmed), "RWRV"),
        (
            Exchange {
                first: Err(-19),
                ..Exchange::new()
            },
            Err(RateSelectionError::Transport(-19)),
            "R",
        ),
        (
            Exchange {
                write: Err(-32),
                ..Exchange::new()
            },
            Err(RateSelectionError::Transport(-32)),
            "RW",
        ),
        (
            Exchange {
                after: Err(-108),
                ..Exchange::new()
            },
            Err(RateSelectionError::Transport(-108)),
            "RWR",
        ),
        (
            Exchange {
                validity: Ok(&[0]),
                ..Exchange::new()
            },
            Ok(RateConfirmation::Invalid),
            "RWRV",
        ),
        (
            Exchange {
                validity: Ok(&[]),
                ..Exchange::new()
            },
            Ok(RateConfirmation::Unavailable),
            "RWRV",
        ),
    ] {
        assert_eq!(clock().select_rate(96_000, true, &mut io), expected);
        assert_eq!(io.wire, wire);
    }
}
#[test]
fn a_different_rate_needs_idle_permission_and_write_access() {
    for (controls, idle, expected) in [
        (7, false, RateSelectionError::Busy),
        (1, true, RateSelectionError::UnsupportedWrite),
    ] {
        let mut io = Exchange::new();
        let clock = SoloStreamClock {
            source_controls: controls,
            ..clock()
        };
        assert_eq!(clock.select_rate(96_000, idle, &mut io), Err(expected));
        assert_eq!(io.wire, "R");
    }
}

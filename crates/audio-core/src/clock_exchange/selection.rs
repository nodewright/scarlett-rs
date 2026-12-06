use super::{ClockReader, RateConfirmation};
use crate::SoloStreamClock;
use crate::solo_control::{ClockFrequencyWrite, clock_frequency_write};

/// Serialized clock I/O on one powered attachment.
pub trait ClockWriter: ClockReader {
    /// Submit both stages of one synchronous frequency write. Return the actual
    /// completed data-stage byte count, including zero on an empty completion.
    ///
    /// # Errors
    /// Return the original transport error on submission or completion failure.
    fn write_frequency(&mut self, request: ClockFrequencyWrite) -> Result<usize, Self::Error>;
}

/// A clock-selection failure before a final device observation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RateSelectionError<E> {
    /// Changing the observed rate requires both directions to be idle.
    Busy,
    /// The resolved clock or requested Solo rate does not permit the write.
    UnsupportedWrite,
    /// The transfer reported this byte count instead of completing four bytes.
    InvalidWriteCount(usize),
    /// First error from the attachment's transport.
    Transport(E),
}

impl SoloStreamClock {
    /// Select `wanted` for `HW_PARAMS` and return its independent readback.
    /// The caller checks this direction's RANGE and peer reservations, holds
    /// the powered attachment, and serializes both directions throughout the
    /// call. `idle` permits a write only while neither direction is active.
    /// A reported match is not a measurement of the hardware frequency.
    ///
    /// # Errors
    /// Returns the first failure without retrying. An unsuccessful OUT leaves
    /// the actual frequency unknown. A later call begins with a fresh read.
    pub fn select_rate<T: ClockWriter>(
        self,
        wanted: u32,
        idle: bool,
        transport: &mut T,
    ) -> Result<RateConfirmation, RateSelectionError<T::Error>> {
        let observed = self
            .confirm_selected_rate(wanted, transport)
            .map_err(RateSelectionError::Transport)?;
        if !matches!(observed, RateConfirmation::Different(_)) {
            return Ok(observed);
        }
        if !idle {
            return Err(RateSelectionError::Busy);
        }
        let request = clock_frequency_write(
            self.control_interface,
            self.source_id,
            self.source_controls,
            wanted,
        )
        .ok_or(RateSelectionError::UnsupportedWrite)?;
        let completed = transport
            .write_frequency(request)
            .map_err(RateSelectionError::Transport)?;
        if completed != request.data.len() {
            return Err(RateSelectionError::InvalidWriteCount(completed));
        }
        self.confirm_selected_rate(wanted, transport)
            .map_err(RateSelectionError::Transport)
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    // Only these prefixes are legal for one call: no second write or retry.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Wire {
        Empty,
        R,
        Rv,
        Rw,
        Rwr,
        Rwrv,
    }

    type Reply<'a> = Result<&'a [u8], u8>;
    type Outcome = Result<RateConfirmation, RateSelectionError<u8>>;

    struct Exchange<'a> {
        clock: SoloStreamClock,
        wanted: u32,
        wire: Wire,
        first: Reply<'a>,
        write: Result<usize, u8>,
        after: Reply<'a>,
        validity: Reply<'a>,
    }

    impl ClockReader for Exchange<'_> {
        type Error = u8;

        fn read(&mut self, setup: [u8; 8]) -> Result<&[u8], u8> {
            let selector = setup[3];
            let (next, size, reply) = match (self.wire, selector) {
                (Wire::Empty, 1) => (Wire::R, 4, self.first),
                (Wire::R, 2) => (Wire::Rv, 1, self.validity),
                (Wire::Rw, 1) => (Wire::Rwr, 4, self.after),
                (Wire::Rwr, 2) => (Wire::Rwrv, 1, self.validity),
                _ => panic!("unexpected clock read or retry"),
            };
            assert_eq!(
                setup,
                [
                    0xa1,
                    1,
                    0,
                    selector,
                    self.clock.control_interface,
                    self.clock.source_id,
                    size,
                    0
                ]
            );
            self.wire = next;
            reply
        }
    }
    impl ClockWriter for Exchange<'_> {
        fn write_frequency(&mut self, request: ClockFrequencyWrite) -> Result<usize, u8> {
            assert!(self.wire == Wire::R);
            assert_eq!(
                request.setup,
                [
                    0x21,
                    1,
                    0,
                    1,
                    self.clock.control_interface,
                    self.clock.source_id,
                    4,
                    0
                ]
            );
            assert_eq!(request.data, self.wanted.to_le_bytes());
            self.wire = Wire::Rw;
            self.write
        }
    }

    fn supported(hz: u32) -> bool {
        matches!(hz, 44_100 | 48_000 | 88_200 | 96_000 | 176_400 | 192_000)
    }

    impl Exchange<'_> {
        // Specify the observation directly from the independently supplied bytes.
        fn observation(
            &self,
            frequency: Reply<'_>,
            read: Wire,
            validated: Wire,
        ) -> (Wire, Outcome) {
            let hz = match frequency {
                Err(e) => return (read, Err(RateSelectionError::Transport(e))),
                Ok([a, b, c, d]) => u32::from_le_bytes([*a, *b, *c, *d]),
                Ok(_) => return (read, Ok(RateConfirmation::Unavailable)),
            };
            if !supported(hz) {
                return (read, Ok(RateConfirmation::Unavailable));
            }
            if hz != self.wanted {
                return (read, Ok(RateConfirmation::Different(hz)));
            }
            if self.clock.source_controls & 4 == 0 {
                return (read, Ok(RateConfirmation::Confirmed));
            }
            (
                validated,
                match self.validity {
                    Err(e) => Err(RateSelectionError::Transport(e)),
                    Ok([0]) => Ok(RateConfirmation::Invalid),
                    Ok([_]) => Ok(RateConfirmation::Confirmed),
                    Ok(_) => Ok(RateConfirmation::Unavailable),
                },
            )
        }

        fn expected(&self, idle: bool) -> (Wire, Outcome) {
            if self.clock.source_id == 0 || self.clock.source_controls & 1 == 0 {
                return (Wire::Empty, Ok(RateConfirmation::Unavailable));
            }
            match self.observation(self.first, Wire::R, Wire::Rv) {
                (Wire::R, Ok(RateConfirmation::Different(_))) => (),
                terminal => return terminal,
            }
            if !idle {
                return (Wire::R, Err(RateSelectionError::Busy));
            }
            if self.clock.source_controls & 2 == 0 || !supported(self.wanted) {
                return (Wire::R, Err(RateSelectionError::UnsupportedWrite));
            }
            match self.write {
                Err(e) => (Wire::Rw, Err(RateSelectionError::Transport(e))),
                Ok(4) => self.observation(self.after, Wire::Rwr, Wire::Rwrv),
                Ok(n) => (Wire::Rw, Err(RateSelectionError::InvalidWriteCount(n))),
            }
        }
    }

    fn reply(bytes: &[u8]) -> Reply<'_> {
        if kani::any() {
            Ok(bytes)
        } else {
            Err(kani::any())
        }
    }

    #[kani::proof]
    fn selection_writes_once_only_on_an_idle_mismatch_and_checks_fresh_readback() {
        let clock = SoloStreamClock {
            control_interface: kani::any(),
            source_id: kani::any(),
            source_controls: kani::any(),
        };
        let wanted = kani::any();
        let idle = kani::any();
        let mut io = Exchange {
            clock,
            wanted,
            wire: Wire::Empty,
            first: reply(kani::arbitrary::any_slice_ref_unbounded::<u8>()),
            write: kani::any(),
            after: reply(kani::arbitrary::any_slice_ref_unbounded::<u8>()),
            validity: reply(kani::arbitrary::any_slice_ref_unbounded::<u8>()),
        };
        let (wire, expected) = io.expected(idle);
        let result = clock.select_rate(wanted, idle, &mut io);
        kani::assert(
            io.wire == wire && result == expected,
            "exact transfer sequence, first error and independently confirmed outcome",
        );
        kani::cover!(!idle && io.wire == Wire::Rv && result == Ok(RateConfirmation::Confirmed));
        kani::cover!(result == Err(RateSelectionError::Busy));
        kani::cover!(result == Err(RateSelectionError::UnsupportedWrite));
        kani::cover!(result == Err(RateSelectionError::InvalidWriteCount(0)));
        kani::cover!(result == Err(RateSelectionError::InvalidWriteCount(5)));
        kani::cover!(io.wire == Wire::Rwr && result == Ok(RateConfirmation::Different(48_000)));
        kani::cover!(io.wire == Wire::Rwrv && result == Ok(RateConfirmation::Confirmed));
        kani::cover!(io.wire == Wire::Rwrv && result == Err(RateSelectionError::Transport(42)));
    }
}

use super::ClockReader;
use crate::SoloStreamClock;

/// Result of comparing a selected Solo frequency to independent device reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RateConfirmation {
    /// Frequency matched; validity, if advertised as readable, was true.
    Confirmed,
    /// The device reported this other supported frequency; validity was not read.
    Different(u32),
    /// Frequency matched but the clock reported that it was invalid.
    Invalid,
    /// A required observation was unavailable or malformed.
    Unavailable,
}

impl SoloStreamClock {
    /// Confirm the frequency and, when readable, the validity of this clock.
    /// The caller serializes access on the powered attachment and checks the
    /// requested rate against the direction's RANGE. No clock write is issued.
    /// Confirmation is a device report, not a measured sample rate.
    ///
    /// # Errors
    /// Returns the first transport error without retrying.
    pub fn confirm_selected_rate<T: ClockReader>(
        self,
        wanted: u32,
        transport: &mut T,
    ) -> Result<RateConfirmation, T::Error> {
        let Some(reported) = self.read_current_rate(transport)? else {
            return Ok(RateConfirmation::Unavailable);
        };
        if reported != wanted {
            return Ok(RateConfirmation::Different(reported));
        }
        if self.source_controls & 4 == 0 {
            return Ok(RateConfirmation::Confirmed);
        }
        Ok(match self.read_validity(transport)? {
            Some(true) => RateConfirmation::Confirmed,
            Some(false) => RateConfirmation::Invalid,
            None => RateConfirmation::Unavailable,
        })
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    struct Reads<'a> {
        clock: SoloStreamClock,
        frequency: Result<&'a [u8], u8>,
        validity: Result<&'a [u8], u8>,
        calls: u8,
    }

    impl ClockReader for Reads<'_> {
        type Error = u8;

        fn read(&mut self, setup: [u8; 8]) -> Result<&[u8], u8> {
            let (selector, length, reply) = match self.calls {
                0 => (1, 4, self.frequency),
                1 => (2, 1, self.validity),
                _ => panic!("a confirmation issued more than two reads"),
            };
            kani::assert(
                setup
                    == [
                        0xa1,
                        1,
                        0,
                        selector,
                        self.clock.control_interface,
                        self.clock.source_id,
                        length,
                        0,
                    ],
                "read the same clock, frequency first and validity second",
            );
            self.calls += 1;
            reply
        }
    }

    #[kani::proof]
    fn confirmation_requires_matching_frequency_and_advertised_validity() {
        let clock = SoloStreamClock {
            control_interface: kani::any(),
            source_id: kani::any(),
            source_controls: kani::any(),
        };
        let wanted: u32 = kani::any();
        let frequency_bytes = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let validity_bytes = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let mut io = Reads {
            clock,
            frequency: if kani::any() {
                Ok(frequency_bytes)
            } else {
                Err(kani::any())
            },
            validity: if kani::any() {
                Ok(validity_bytes)
            } else {
                Err(kani::any())
            },
            calls: 0,
        };
        let got = clock.confirm_selected_rate(wanted, &mut io);
        let readable = clock.source_id != 0 && clock.source_controls & 1 != 0;
        let rate = match frequency_bytes {
            [a, b, c, d] => match u32::from_le_bytes([*a, *b, *c, *d]) {
                hz @ (44_100 | 48_000 | 88_200 | 96_000 | 176_400 | 192_000) => Some(hz),
                _ => None,
            },
            _ => None,
        };
        let needs_validity = readable
            && io.frequency.is_ok()
            && rate == Some(wanted)
            && clock.source_controls & 4 != 0;
        kani::assert(
            io.calls == u8::from(readable) + u8::from(needs_validity),
            "perform only the reads authorized by the descriptor and first observation",
        );
        let expected = match (readable, io.frequency, rate) {
            (false, _, _) | (true, Ok(_), None) => Ok(RateConfirmation::Unavailable),
            (true, Err(error), _) => Err(error),
            (true, Ok(_), Some(hz)) if hz != wanted => Ok(RateConfirmation::Different(hz)),
            _ if !needs_validity => Ok(RateConfirmation::Confirmed),
            _ => io.validity.map(|reply| match reply {
                [0] => RateConfirmation::Invalid,
                [_] => RateConfirmation::Confirmed,
                _ => RateConfirmation::Unavailable,
            }),
        };
        kani::assert(
            got == expected,
            "confirmation reflects both independent replies and the first transport error",
        );
        kani::cover!(needs_validity && got == Ok(RateConfirmation::Invalid));
        kani::cover!(needs_validity && got == Ok(RateConfirmation::Confirmed));
        kani::cover!(!needs_validity && got == Ok(RateConfirmation::Confirmed));
        kani::cover!(got == Ok(RateConfirmation::Different(44_100)));
        kani::cover!(needs_validity && got == Err(42));
    }
}

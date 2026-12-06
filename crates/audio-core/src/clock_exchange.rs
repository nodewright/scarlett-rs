//! UAC2 clock queries and idle rate selection for a resolved Solo stream.

mod counted;
pub use counted::{ClockReadError, CountedClockReader};
mod pcm;
pub use pcm::SoloPcmRates;
mod confirmation;
pub use confirmation::RateConfirmation;
mod selection;
pub use selection::{ClockWriter, RateSelectionError};

use crate::SoloStreamClock;
use crate::solo_control::{
    ClockRangeRead, clock_frequency_request, clock_validity_request, decode_clock_validity,
    decode_solo_clock_rate, solo_clock_range_supports,
};

/// Serialized `AudioControl` reads on the attachment that supplied the descriptors.
pub trait ClockReader {
    /// Transport failure, including disconnect or cancellation.
    type Error;

    /// Return only bytes actually received for this setup packet.
    ///
    /// # Errors
    /// Return the transport error on submission or completion failure.
    fn read(&mut self, setup: [u8; 8]) -> Result<&[u8], Self::Error>;
}

impl SoloStreamClock {
    /// Read this source's reported sampling frequency in hertz.
    /// An unreadable source, wrong reply length or rate outside the Solo profile
    /// gives `None`. This does not query clock validity or the supported range.
    ///
    /// # Errors
    /// Returns the transport error from the frequency read.
    pub fn read_current_rate<T: ClockReader>(
        self,
        transport: &mut T,
    ) -> Result<Option<u32>, T::Error> {
        if self.source_controls & 1 == 0 {
            return Ok(None);
        }
        let Some(setup) = clock_frequency_request(self.control_interface, self.source_id) else {
            return Ok(None);
        };
        Ok(decode_solo_clock_rate(transport.read(setup)?))
    }

    /// Read this source's clock-validity flag independently of its frequency.
    /// A complete zero byte gives `Some(false)`; an unreadable source or
    /// malformed reply gives `None`.
    ///
    /// # Errors
    /// Returns the transport error from the validity read.
    pub fn read_validity<T: ClockReader>(
        self,
        transport: &mut T,
    ) -> Result<Option<bool>, T::Error> {
        let Some(setup) =
            clock_validity_request(self.control_interface, self.source_id, self.source_controls)
        else {
            return Ok(None);
        };
        Ok(decode_clock_validity(transport.read(setup)?))
    }

    /// Probe the subrange count, then read the table on the same clock source.
    /// A valid table gives `Some(true)` only for an advertised Solo rate.
    /// An unreadable source, unusable count or malformed table gives `None`.
    ///
    /// # Errors
    /// Returns the first transport error without retrying.
    pub fn read_rate_support<T: ClockReader>(
        self,
        hz: u32,
        transport: &mut T,
    ) -> Result<Option<bool>, T::Error> {
        self.read_range(hz, transport, solo_clock_range_supports)
    }

    // Interpret the second reply while the backend's buffer is borrowed.
    // The count passed to the decoder comes from the first transfer.
    fn read_range<T: ClockReader>(
        self,
        hz: u32,
        transport: &mut T,
        decode: impl FnOnce(u16, &[u8], u32) -> Option<bool>,
    ) -> Result<Option<bool>, T::Error> {
        Ok(self
            .range_reply(transport)?
            .and_then(|(count, table)| decode(count, table, hz)))
    }

    fn range_reply<T: ClockReader>(
        self,
        transport: &mut T,
    ) -> Result<Option<(u16, &[u8])>, T::Error> {
        if self.source_controls & 1 == 0 {
            return Ok(None);
        }
        let query = ClockRangeRead {
            control_interface: self.control_interface,
            clock_source: self.source_id,
        };
        let Some(probe) = query.count_request() else {
            return Ok(None);
        };
        let prefix = transport.read(probe)?;
        let Some(request) = query.table_request(prefix) else {
            return Ok(None);
        };
        // The table request requires exactly two count bytes. Retain the
        // probed count before the backend can reuse its receive buffer.
        let count = u16::from_le_bytes([prefix[0], prefix[1]]);
        let table = transport.read(request)?;
        Ok(Some((count, table)))
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    struct CurrentRead<'a> {
        setup: Option<[u8; 8]>,
        reply: Result<&'a [u8], u8>,
    }

    impl ClockReader for CurrentRead<'_> {
        type Error = u8;

        fn read(&mut self, setup: [u8; 8]) -> Result<&[u8], u8> {
            kani::assert(self.setup.is_none(), "a CUR query never retries");
            self.setup = Some(setup);
            self.reply
        }
    }

    fn current_query<'a>(bytes: &'a [u8]) -> (SoloStreamClock, CurrentRead<'a>) {
        let clock = SoloStreamClock {
            control_interface: kani::any(),
            source_id: kani::any(),
            source_controls: kani::any(),
        };
        let reply = if kani::any() {
            Ok(bytes)
        } else {
            Err(kani::any())
        };
        (clock, CurrentRead { setup: None, reply })
    }

    #[kani::proof]
    fn current_rate_requires_one_matching_frequency_read() {
        let bytes = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let (clock, mut io) = current_query(bytes);
        let readable = clock.source_id != 0 && clock.source_controls & 1 != 0;
        let expected = if readable {
            io.reply.map(|data| match *data {
                [a, b, c, d] => match u32::from_le_bytes([a, b, c, d]) {
                    hz @ (44_100 | 48_000 | 88_200 | 96_000 | 176_400 | 192_000) => Some(hz),
                    _ => None,
                },
                _ => None,
            })
        } else {
            Ok(None)
        };
        let result = clock.read_current_rate(&mut io);
        let setup = [
            0xa1,
            1,
            0,
            1,
            clock.control_interface,
            clock.source_id,
            4,
            0,
        ];
        kani::assert(
            io.setup == readable.then_some(setup) && result == expected,
            "report only the complete frequency CUR on its readable source",
        );
        kani::cover!(io.setup.is_none() && clock.source_controls == 4 && clock.source_id != 0);
        kani::cover!(result == Ok(Some(192_000)));
        kani::cover!(io.setup.is_some() && bytes.len() > 4 && result == Ok(None));
        kani::cover!(result.is_err());
    }

    #[kani::proof]
    fn validity_requires_one_matching_validity_read() {
        let bytes = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let (clock, mut io) = current_query(bytes);
        let readable = clock.source_id != 0 && clock.source_controls & 4 != 0;
        let expected = if readable {
            io.reply.map(|data| match *data {
                [byte] => Some(byte != 0),
                _ => None,
            })
        } else {
            Ok(None)
        };
        let result = clock.read_validity(&mut io);
        let setup = [
            0xa1,
            1,
            0,
            2,
            clock.control_interface,
            clock.source_id,
            1,
            0,
        ];
        kani::assert(
            io.setup == readable.then_some(setup) && result == expected,
            "report only the complete validity CUR on its readable source",
        );
        kani::cover!(io.setup.is_none() && clock.source_controls == 1 && clock.source_id != 0);
        kani::cover!(result == Ok(Some(false)));
        kani::cover!(result == Ok(Some(true)) && bytes[0] == 0x80);
        kani::cover!(io.setup.is_some() && bytes.len() > 1 && result == Ok(None));
        kani::cover!(result.is_err());
    }

    struct Reader<'a> {
        target: SoloStreamClock,
        count: Result<&'a [u8], u8>,
        table: Result<&'a [u8], u8>,
        calls: u8,
    }

    #[kani::proof]
    #[kani::unwind(9)]
    fn pcm_rates_select_one_clock_and_compact_its_six_rate_intersection() {
        use crate::probe_claims::SoloInterfaceClaims;
        use crate::probe_startup::SoloWithDuplexPcm;
        use crate::{SoloEndpoint, SoloProbeConfiguration};

        let playback = SoloStreamClock {
            control_interface: kani::any(),
            source_id: 0x29,
            source_controls: kani::any(),
        };
        let capture = SoloStreamClock {
            source_id: 0x31,
            source_controls: kani::any(),
            ..playback
        };
        let pcm = SoloWithDuplexPcm {
            card: (),
            firmware: 0,
            interfaces: SoloInterfaceClaims {
                playback: (),
                capture: (),
                vendor: (),
                configuration: SoloProbeConfiguration {
                    playback_clock: playback,
                    capture_clock: capture,
                    vendor_interface: 3,
                },
            },
        };
        let capture_selected: bool = kani::any();
        let (direction, target) = if capture_selected {
            (SoloEndpoint::Capture, capture)
        } else {
            (SoloEndpoint::Playback, playback)
        };
        let profile: [u32; 6] = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000];
        let selected: [bool; 6] = kani::any();
        let mut table = [0; 74];
        table[0] = 6;
        for (i, hz) in profile.iter().enumerate() {
            let point = (hz + u32::from(!selected[i])).to_le_bytes();
            let at = 2 + 12 * i;
            table[at..at + 4].copy_from_slice(&point);
            table[at + 4..at + 8].copy_from_slice(&point);
        }
        let malformed: bool = kani::any();
        table[70] = u8::from(malformed); // nonzero resolution on last point
        let mut io = Reader {
            target,
            count: if kani::any() { Ok(&[6, 0]) } else { Err(7) },
            table: if kani::any() { Ok(&table) } else { Err(9) },
            calls: 0,
        };
        let outcome = pcm.read_pcm_rates(direction, &mut io);
        if target.source_controls & 1 == 0 {
            assert!(io.calls == 0 && outcome == Ok(None));
        } else if io.count.is_err() {
            assert!(io.calls == 1 && outcome == Err(7));
        } else {
            assert!(io.calls == 2);
            if io.table.is_err() {
                assert!(outcome == Err(9));
            } else if malformed {
                assert!(outcome == Ok(None));
            } else {
                let list = outcome.unwrap().unwrap();
                let mut observed = list.as_slice().iter().copied();
                for (i, hz) in profile.iter().enumerate() {
                    if selected[i] {
                        assert_eq!(observed.next(), Some(*hz));
                    }
                }
                assert!(observed.next().is_none());
                kani::cover!(list.as_slice().len() == 6 && capture_selected);
                kani::cover!(list.as_slice().is_empty() && !capture_selected);
                kani::cover!(list.as_slice() == [48_000, 176_400]);
            }
        }
    }

    impl ClockReader for Reader<'_> {
        type Error = u8;

        fn read(&mut self, setup: [u8; 8]) -> Result<&[u8], u8> {
            kani::assert(
                self.calls < 2
                    && self.target.source_id != 0
                    && self.target.source_controls & 1 != 0,
                "read only a frequency-readable nonzero source and never retry",
            );
            kani::assert(
                setup[..6]
                    == [
                        0xa1,
                        2,
                        0,
                        1,
                        self.target.control_interface,
                        self.target.source_id,
                    ],
                "both requests address the same frequency RANGE",
            );
            self.calls += 1;
            let length = u32::from(u16::from_le_bytes([setup[6], setup[7]]));
            if self.calls == 1 {
                kani::assert(length == 2, "first request probes two count bytes");
                self.count
            } else {
                let [lo, hi] = *self.count.unwrap() else {
                    unreachable!()
                };
                let count = u32::from(u16::from_le_bytes([lo, hi]));
                kani::assert(
                    count > 0 && length == 2 + 12 * count,
                    "size the second read from the complete probe",
                );
                self.table
            }
        }
    }

    #[kani::proof]
    #[kani::unwind(8)]
    fn clock_range_requires_both_matching_reads() {
        let target = SoloStreamClock {
            control_interface: kani::any(),
            source_id: kani::any(),
            source_controls: kani::any(),
        };
        let prefix = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let table = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let mut io = Reader {
            target,
            count: if kani::any() {
                Ok(prefix)
            } else {
                Err(kani::any())
            },
            table: if kani::any() {
                Ok(table)
            } else {
                Err(kani::any())
            },
            calls: 0,
        };
        // A decoder may report any observation, including unknown. Check
        // which bytes reach it without duplicating its subrange arithmetic.
        let observation: Option<bool> = kani::any();
        let expected = match (
            target.source_id != 0 && target.source_controls & 1 != 0,
            io.count,
        ) {
            (false, _) => (0, Ok(None)),
            (true, Err(error)) => (1, Err(error)),
            (true, Ok([lo, hi])) => {
                let count = u16::from_le_bytes([*lo, *hi]);
                if (1..=5461).contains(&count) {
                    (2, io.table.map(|_| observation))
                } else {
                    (1, Ok(None))
                }
            }
            (true, Ok(_)) => (1, Ok(None)),
        };
        let should_decode = expected.0 == 2 && io.table.is_ok();
        let hz: u32 = kani::any();
        let mut decoded = false;
        let result = target.read_range(hz, &mut io, |count, bytes, query| {
            decoded = true;
            kani::assert(
                prefix == count.to_le_bytes() && core::ptr::eq(bytes, table) && query == hz,
                "decode the original count, entire second reply and queried hertz",
            );
            observation
        });
        kani::assert(
            decoded == should_decode && (io.calls, result) == expected,
            "exact read count and first error or decoder observation",
        );
        kani::cover!(io.calls == 0 && target.source_controls == 0xfe && target.source_id != 0);
        kani::cover!(io.calls == 1 && prefix == [0x56, 0x15] && result == Ok(None));
        kani::cover!(io.calls == 2 && prefix == [0x55, 0x15] && result.is_err());
        kani::cover!(decoded && prefix == [0x55, 0x15] && table.len() == 65_534);
        kani::cover!(decoded && table.len() > 65_535 && result == Ok(None));
    }

    // Exercise the public decoder binding independently of the transport
    // proof. The first row is discrete; the second spans a four-hertz grid.
    #[kani::proof]
    #[kani::unwind(8)]
    fn rate_query_reports_membership_for_the_requested_hertz() {
        let target = SoloStreamClock {
            control_interface: kani::any(),
            source_id: kani::any(),
            source_controls: kani::any(),
        };
        kani::assume(target.source_id != 0 && target.source_controls & 1 != 0);
        let point: u32 = kani::any();
        let min: u32 = kani::any();
        let max: u32 = kani::any();
        let mut table = [0; 26];
        table[0] = 2;
        table[2..6].copy_from_slice(&point.to_le_bytes());
        table[6..10].copy_from_slice(&point.to_le_bytes());
        table[14..18].copy_from_slice(&min.to_le_bytes());
        table[18..22].copy_from_slice(&max.to_le_bytes());
        table[22] = 4;
        let mut io = Reader {
            target,
            count: Ok(&[2, 0]),
            table: Ok(&table),
            calls: 0,
        };
        let hz: u32 = kani::any();
        let result = target.read_rate_support(hz, &mut io);
        let valid = point < min && min < max && min % 4 == max % 4;
        let on_grid = min <= hz && hz <= max && hz % 4 == min % 4;
        let solo = matches!(hz, 44_100 | 48_000 | 88_200 | 96_000 | 176_400 | 192_000);
        kani::assert(
            io.calls == 2 && result == Ok(valid.then_some(solo && (hz == point || on_grid))),
            "report only the queried Solo rate from the complete table",
        );
        kani::cover!(result == Ok(Some(true)) && min < hz && hz < max);
        kani::cover!(result == Ok(Some(false)) && hz == 48_000);
        kani::cover!(result == Ok(None) && hz == point && min > max);
    }
}

//! Read-only UAC2 clock queries for a resolved Solo stream.

use crate::SoloStreamClock;
use crate::solo_control::{ClockRangeRead, solo_clock_range_supports};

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
        Ok(solo_clock_range_supports(count, table, hz))
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    struct Reader<'a> {
        target: SoloStreamClock,
        count: Result<&'a [u8], u8>,
        table: Result<&'a [u8], u8>,
        calls: u8,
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
        // At most two complete rows in this composition proof. The separate
        // Creusot contract on the production decoder covers arbitrary tables.
        kani::assume(table.len() <= 26);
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
        let hz: u32 = kani::any();
        let expected = match (
            target.source_id != 0 && target.source_controls & 1 != 0,
            io.count,
        ) {
            (false, _) => (0, Ok(None)),
            (true, Err(error)) => (1, Err(error)),
            (true, Ok([lo, hi])) => {
                let count = u16::from_le_bytes([*lo, *hi]);
                if (1..=5461).contains(&count) {
                    (
                        2,
                        io.table
                            .map(|bytes| solo_clock_range_supports(count, bytes, hz)),
                    )
                } else {
                    (1, Ok(None))
                }
            }
            (true, Ok(_)) => (1, Ok(None)),
        };
        let result = target.read_rate_support(hz, &mut io);
        kani::assert(
            (io.calls, result) == expected,
            "exact read count and first error or validated membership",
        );
        kani::cover!(io.calls == 0 && target.source_controls == 0xfe && target.source_id != 0);
        kani::cover!(io.calls == 1 && prefix == [0x56, 0x15] && result == Ok(None));
        kani::cover!(io.calls == 2 && prefix == [0x55, 0x15] && result.is_err());
        kani::cover!(result == Ok(Some(true)) && table.len() == 26);
        kani::cover!(result == Ok(Some(false)) && hz == 48_000);
    }
}

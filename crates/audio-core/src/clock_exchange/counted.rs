use super::ClockReader;

/// Failure to perform a counted class-interface IN transfer.
#[derive(Debug, Eq, PartialEq)]
pub enum ClockReadError<E> {
    /// Not a nonempty class-interface IN request on the bound interface.
    InvalidSetup,
    /// The requested data stage does not fit the caller's scratch buffer.
    BufferTooSmall,
    /// The backend reported more completed bytes than it was offered.
    InvalidCount,
    /// Original submission or completion error.
    Backend(E),
}

/// Adapt a synchronous EP0 backend's actual byte count to a borrowed clock reply.
///
/// The clock query supplies the request, selector and entity for the resolved
/// source. This adapter checks transfer framing; it does not authorize arbitrary
/// class requests from userspace.
pub struct CountedClockReader<'a, F> {
    interface: u8,
    scratch: &'a mut [u8],
    read_into: F,
}

impl<'a, F, E> CountedClockReader<'a, F>
where
    F: FnMut([u8; 8], &mut [u8]) -> Result<usize, E>,
{
    /// The caller holds one live, powered attachment and its stable interface.
    /// `read_into` must return only after it has finished accessing the buffer.
    /// On success it writes the received bytes at the start of that buffer and
    /// returns their actual count (which may be zero).
    pub fn new(interface: u8, scratch: &'a mut [u8], read_into: F) -> Self {
        Self {
            interface,
            scratch,
            read_into,
        }
    }
}

impl<F, E> ClockReader for CountedClockReader<'_, F>
where
    F: FnMut([u8; 8], &mut [u8]) -> Result<usize, E>,
{
    type Error = ClockReadError<E>;

    fn read(&mut self, setup: [u8; 8]) -> Result<&[u8], Self::Error> {
        let requested = usize::from(u16::from_le_bytes([setup[6], setup[7]]));
        if setup[0] != 0xa1 || setup[4] != self.interface || requested == 0 {
            return Err(ClockReadError::InvalidSetup);
        }
        let buf = self
            .scratch
            .get_mut(..requested)
            .ok_or(ClockReadError::BufferTooSmall)?;
        let count = (self.read_into)(setup, buf).map_err(ClockReadError::Backend)?;
        buf.get(..count).ok_or(ClockReadError::InvalidCount)
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn clock_read_exposes_only_the_completed_data_stage() {
        let setup: [u8; 8] = kani::any();
        let interface: u8 = kani::any();
        let scratch = kani::arbitrary::any_slice_mut_unbounded::<u8>();
        let start = scratch.as_ptr();
        let capacity = scratch.len();
        let requested = usize::from(setup[6]) + 256 * usize::from(setup[7]);
        let completion: Result<usize, i32> = kani::any();
        let offset: usize = kani::any();
        let byte: u8 = kani::any();
        let mut called = false;
        let mut reader = CountedClockReader::new(interface, scratch, |seen, buf| {
            kani::assert(!called && seen == setup, "forward the original setup once");
            called = true;
            kani::assert(
                buf.as_ptr() == start && buf.len() == requested,
                "offer exactly the requested scratch prefix",
            );
            if offset < buf.len() {
                buf[offset] = byte;
            }
            completion
        });

        let result = reader.read(setup);
        let valid = setup[0] == 0xa1 && setup[4] == interface && requested != 0;
        match (valid, requested <= capacity, completion) {
            (false, _, _) => kani::assert(
                matches!(result, Err(ClockReadError::InvalidSetup)),
                "reject invalid setup",
            ),
            (true, false, _) => kani::assert(
                matches!(result, Err(ClockReadError::BufferTooSmall)),
                "reject insufficient capacity",
            ),
            (_, _, Err(error)) => kani::assert(
                matches!(result, Err(ClockReadError::Backend(e)) if e == error),
                "preserve backend error",
            ),
            (_, _, Ok(count)) if count > requested => {
                kani::assert(
                    matches!(result, Err(ClockReadError::InvalidCount)),
                    "reject overcount",
                );
            }
            (_, _, Ok(count)) => {
                let reply = result.unwrap();
                kani::assert(
                    reply.as_ptr() == start && reply.len() == count,
                    "return exactly the completed prefix",
                );
                kani::assert(
                    offset >= count || reply[offset] == byte,
                    "retain each received byte",
                );
            }
        }
        kani::assert(
            called == (valid && requested <= capacity),
            "admit before I/O",
        );
        kani::cover!(!valid && requested <= capacity);
        kani::cover!(valid && requested > capacity);
        kani::cover!(called && completion == Err(-32));
        kani::cover!(called && completion == Ok(usize::MAX));
        kani::cover!(called && completion == Ok(0));
        kani::cover!(called && requested == 4 && completion == Ok(1));
        kani::cover!(called && requested == 65535 && completion == Ok(65535));
    }
}

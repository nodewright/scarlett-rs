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
    /// `read_into` must return only after it has finished accessing the buffer;
    /// on success it must have written the first `count` bytes of the reply.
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
        if setup[4] != self.interface {
            return Err(ClockReadError::InvalidSetup);
        }
        let requested = usize::from(u16::from_le_bytes([setup[6], setup[7]]));
        let buf = self
            .scratch
            .get_mut(..requested)
            .ok_or(ClockReadError::BufferTooSmall)?;
        (self.read_into)(setup, buf).map_err(ClockReadError::Backend)?;
        Ok(buf)
    }
}

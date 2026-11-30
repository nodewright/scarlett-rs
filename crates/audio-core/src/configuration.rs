use super::{SoloEndpoint, parse_solo_endpoint};
use ConfigurationError::{Malformed, UnsupportedStreams};

mod clock;
pub use clock::{SoloStreamClock, solo_configuration_clock};

#[cfg(kani)]
mod proofs;

/// A malformed descriptor stream or a configuration without the expected Solo streams.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigurationError {
    /// The descriptor stream is truncated or structurally invalid.
    Malformed,
    /// A required endpoint or stream format is missing, ambiguous or incompatible.
    UnsupportedStreams,
}

/// Check the endpoints and UAC2 PCM format of both active Solo altsettings.
/// Each must declare two channels, four-byte subslots and 24 significant bits.
/// Device identity, negotiated speed, clock entities and rates are separate checks.
///
/// # Errors
///
/// Returns [`ConfigurationError::Malformed`] for invalid framing and
/// [`ConfigurationError::UnsupportedStreams`] for missing, duplicate or incompatible declarations.
pub fn validate_solo_streaming_endpoints(configuration: &[u8]) -> Result<(), ConfigurationError> {
    let [9, 2, low, high, _, _, _, _, _, body @ ..] = configuration else {
        return Err(Malformed);
    };
    if usize::from(u16::from_le_bytes([*low, *high])) != configuration.len() {
        return Err(Malformed);
    }
    let mut streams = Streams::default();
    let mut remaining = body;
    while !remaining.is_empty() {
        remaining = streams.consume(remaining)?;
    }
    if streams.playback.complete() && streams.capture.complete() {
        Ok(())
    } else {
        Err(UnsupportedStreams)
    }
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Status {
    #[default]
    Absent,
    Declared,
    Found,
}

#[derive(Clone, Copy, Default)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct Stream {
    endpoint: Status,
    general: bool,
    type_i: bool,
}

impl Stream {
    fn complete(self) -> bool {
        self.endpoint == Status::Found && self.general && self.type_i
    }

    fn record_format(&mut self, descriptor: &[u8]) -> Result<(), ConfigurationError> {
        let seen = match descriptor {
            // AS_GENERAL: Type I, bmFormats = PCM alone (little endian), stereo.
            [16, 0x24, 1, _, _, 1, 1, 0, 0, 0, 2, _, _, _, _, _] => &mut self.general,
            [6, 0x24, 2, 1, 4, 24] => &mut self.type_i,
            [16, 0x24, 1, ..] | [6, 0x24, 2, 1, ..] => return Err(UnsupportedStreams),
            [_, 0x24, 2, ty, ..] if *ty != 1 => return Err(UnsupportedStreams),
            [_, 0x24] | [_, 0x24, 1 | 2, ..] => return Err(Malformed),
            _ => return Ok(()), // unrelated AudioStreaming subtype
        };
        if *seen {
            return Err(UnsupportedStreams);
        }
        *seen = true;
        Ok(())
    }
}

#[derive(Clone, Copy, Default)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct Streams {
    active: Option<SoloEndpoint>,
    playback: Stream,
    capture: Stream,
}

impl Streams {
    fn stream_mut(&mut self, direction: SoloEndpoint) -> &mut Stream {
        match direction {
            SoloEndpoint::Playback => &mut self.playback,
            SoloEndpoint::Capture => &mut self.capture,
        }
    }

    /// Consume exactly one length-delimited descriptor, or abort the scan.
    fn consume<'a>(&mut self, remaining: &'a [u8]) -> Result<&'a [u8], ConfigurationError> {
        let &length = remaining.first().ok_or(Malformed)?;
        if length < 2 {
            return Err(Malformed);
        }
        let (descriptor, tail) = remaining.split_at_checked(length.into()).ok_or(Malformed)?;
        match descriptor {
            [9, 4, number, alt, count, class, subclass, protocol, _] => {
                self.active = match (number, alt) {
                    (1, 1) => Some(SoloEndpoint::Playback),
                    (2, 1) => Some(SoloEndpoint::Capture),
                    _ => None,
                };
                if let Some(direction) = self.active {
                    let status = &mut self.stream_mut(direction).endpoint;
                    if *status != Status::Absent
                        || (*count, *class, *subclass, *protocol) != (1, 1, 2, 0x20)
                    {
                        return Err(UnsupportedStreams);
                    }
                    *status = Status::Declared;
                }
            }
            [_, 2 | 4, ..] => return Err(Malformed), // nested config or malformed interface
            [_, 0x24, ..] => {
                if let Some(direction) = self.active {
                    self.stream_mut(direction).record_format(descriptor)?;
                }
            }
            [_, 5, ..] => {
                if descriptor.len() < 7 {
                    return Err(Malformed);
                }
                if let Some(direction) = self.active {
                    let status = &mut self.stream_mut(direction).endpoint;
                    if *status != Status::Declared
                        || parse_solo_endpoint(descriptor) != Some(direction)
                    {
                        return Err(UnsupportedStreams);
                    }
                    *status = Status::Found;
                }
            }
            _ => {}
        }
        Ok(tail)
    }
}

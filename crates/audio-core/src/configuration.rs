use super::{SoloEndpoint, parse_solo_endpoint};
use ConfigurationError::{Malformed, UnsupportedStreams};

#[cfg(kani)]
mod proofs;

/// A malformed descriptor stream or a configuration without the expected Solo endpoints.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigurationError {
    /// The descriptor stream is truncated or structurally invalid.
    Malformed,
    /// The configuration lacks an unambiguous pair of supported streaming endpoints.
    UnsupportedStreams,
}

/// Check the endpoint topology of one complete high-speed Solo configuration.
/// Device identity, negotiated speed, UAC2 formats and clock entities are
/// separate checks. Class-specific descriptor payloads are skipped by length.
///
/// # Errors
///
/// Returns [`ConfigurationError::Malformed`] for invalid framing and
/// [`ConfigurationError::UnsupportedStreams`] for missing or mismatched streams.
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
    if streams.playback == Status::Found && streams.capture == Status::Found {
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
struct Streams {
    active: Option<SoloEndpoint>,
    playback: Status,
    capture: Status,
}

impl Streams {
    fn status_mut(&mut self, direction: SoloEndpoint) -> &mut Status {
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
                    let status = self.status_mut(direction);
                    if *status != Status::Absent
                        || (*count, *class, *subclass, *protocol) != (1, 1, 2, 0x20)
                    {
                        return Err(UnsupportedStreams);
                    }
                    *status = Status::Declared;
                }
            }
            [_, 2 | 4, ..] => return Err(Malformed), // nested config or malformed interface
            [_, 5, ..] => {
                if descriptor.len() < 7 {
                    return Err(Malformed);
                }
                if let Some(direction) = self.active {
                    let status = self.status_mut(direction);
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

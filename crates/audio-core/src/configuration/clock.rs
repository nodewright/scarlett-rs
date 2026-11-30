use super::{SoloEndpoint, Streams, configuration_body, split_descriptor};
use crate::clock_source::linked_source;

/// Descriptor target for clock reads on one Scarlett Solo attachment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SoloStreamClock {
    /// Number of the owning `AudioControl` interface.
    pub control_interface: u8,
    /// Linked frequency-readable clock source entity.
    pub source_id: u8,
    /// `bmControls` from that same clock source descriptor.
    pub source_controls: u8,
}

/// Resolve the selected direction's clock in one complete Solo configuration.
/// Requires the observed UAC2 function (interfaces 0–2), its bounded control
/// block, and valid endpoints and formats on both streams. Returns `None` for
/// missing, ambiguous, unsupported or malformed routing. Device identity,
/// active altsetting selection and successful control transfers are separate.
#[must_use]
pub fn solo_configuration_clock(
    configuration: &[u8],
    direction: SoloEndpoint,
) -> Option<SoloStreamClock> {
    let mut remaining = configuration_body(configuration).ok()?;
    let mut streams = Streams::default();
    let mut in_function = false;
    let mut control = None;
    while !remaining.is_empty() {
        let (descriptor, tail) = split_descriptor(remaining).ok()?;
        remaining = tail;
        match descriptor {
            [_, 11, ..] => {
                in_function = solo_association(descriptor)?;
                streams.active = None;
                if in_function {
                    if control.is_some() {
                        return None;
                    }
                    let (block, after_control) = split_control_block(tail)?;
                    control = Some(block);
                    remaining = after_control;
                }
            }
            // Interface zero is consumed only immediately after its own IAD.
            [9, 4, 0, ..] => return None,
            [9, 4, 1 | 2, ..] if !in_function => return None,
            [9, 4, 3..=255, ..] => in_function = false,
            _ => {}
        }
        streams.record(descriptor).ok()?;
    }
    if !streams.complete() {
        return None;
    }
    let link = streams.stream_mut(direction).terminal_link?;
    let (source_id, source_controls) = linked_source(control?, direction, link)?;
    Some(SoloStreamClock {
        control_interface: 0,
        source_id,
        source_controls,
    })
}

/// A different function may coexist only outside the Solo's interface range.
fn solo_association(descriptor: &[u8]) -> Option<bool> {
    match descriptor {
        [8, 11, 0, 3, 1, 0, 0x20, _] => Some(true),
        [8, 11, first @ 3..=255, count @ 1..=255, _, _, _, _]
            if u16::from(*first) + u16::from(*count) <= 256 =>
        {
            Some(false)
        }
        _ => None,
    }
}

fn split_control_block(input: &[u8]) -> Option<(&[u8], &[u8])> {
    let [9, 4, 0, 0, 0, 1, 1, 0x20, _, ac @ ..] = input else {
        return None;
    };
    let [9, 0x24, 1, 0, 2, _, low, high, _, ..] = ac else {
        return None;
    };
    let length = usize::from(u16::from_le_bytes([*low, *high]));
    let (block, streams) = ac.split_at_checked(length)?;
    // A short wTotalLength must not hide further AC entities. The Solo has
    // no control endpoint: its next descriptor starts a streaming interface.
    (length >= 9 && matches!(streams, [9, 4, 1 | 2, ..])).then_some((block, streams))
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(9)] // longest reference prefix has eight bytes
    fn control_length_stays_within_the_configuration() {
        let bytes = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        kani::assume(bytes.len() <= usize::from(u16::MAX));
        let result = split_control_block(bytes);
        let mut valid = false;
        if bytes.len() >= 18 {
            let length = usize::from(u16::from_le_bytes([bytes[15], bytes[16]]));
            let end = 9 + length;
            valid = bytes.starts_with(&[9, 4, 0, 0, 0, 1, 1, 0x20])
                && bytes[9..].starts_with(&[9, 0x24, 1, 0, 2])
                && length >= 9
                && end + 3 <= bytes.len()
                && bytes[end] == 9
                && bytes[end + 1] == 4
                && matches!(bytes[end + 2], 1 | 2);
            if let Some((block, streams)) = result {
                kani::assert(
                    block.len() == length && block.as_ptr() == bytes[9..].as_ptr(),
                    "control block has exactly the declared extent",
                );
                kani::assert(
                    streams.len() == bytes.len() - end && streams.as_ptr() == bytes[end..].as_ptr(),
                    "scan resumes at the next interface boundary",
                );
                kani::cover!(length > 255 && bytes.len() == usize::from(u16::MAX));
            }
        }
        kani::assert(result.is_some() == valid, "exact bounded Solo AC envelope");
    }

    // Both proofs use the same complete tree and symbolic terminal/source fields.
    fn stock_tree(
        first: u8,
        count: u8,
        controls: u8,
        play_link: u8,
        cap_link: u8,
        crossed: bool,
    ) -> [u8; 271] {
        let mut fixture = *include_bytes!("../../tests/fixtures/solo-0645-config.bin");
        fixture[11] = first;
        fixture[12] = count;
        fixture[40] = controls;
        fixture[166] = play_link;
        fixture[221] = cap_link;
        fixture[202] = if crossed { 3 } else { 2 };
        fixture
    }

    #[kani::proof]
    #[kani::unwind(3)] // a foreign IAD can reach at most the following AC interface
    fn configuration_rejects_other_association_ranges() {
        let first: u8 = kani::any();
        let count: u8 = kani::any();
        kani::assume(first != 0 || count != 3);
        let fixture = stock_tree(
            first,
            count,
            kani::any(),
            kani::any(),
            kani::any(),
            kani::any(),
        );
        let result = solo_configuration_clock(&fixture, kani::any());
        kani::assert(
            result.is_none(),
            "a different association cannot own the Solo clock",
        );
        kani::cover!(first == 3 && count == 1 && result.is_none());
        kani::cover!(first == 0 && count == 2 && result.is_none());
    }

    #[kani::proof]
    #[kani::unwind(16)] // fifteen outer steps including the vendor endpoint
    fn configuration_resolves_only_its_own_stream_clock() {
        let direction: SoloEndpoint = kani::any();
        let controls: u8 = kani::any();
        let play_link: u8 = kani::any();
        let cap_link: u8 = kani::any();
        let crossed: bool = kani::any();
        let fixture = stock_tree(0, 3, controls, play_link, cap_link, crossed);
        let result = solo_configuration_clock(&fixture, direction);
        let linked = match direction {
            SoloEndpoint::Playback => play_link == 2,
            SoloEndpoint::Capture => cap_link == 22,
        };
        let valid = !crossed && controls & 1 != 0 && linked;
        kani::assert(
            result
                == valid.then_some(SoloStreamClock {
                    control_interface: 0,
                    source_id: 0x29,
                    source_controls: controls,
                }),
            "target and controls belong to the selected terminal in this function",
        );
        kani::cover!(result.is_some() && direction == SoloEndpoint::Capture && play_link != 2);
        kani::cover!(result.is_some() && direction == SoloEndpoint::Playback && cap_link != 22);
        kani::cover!(result.is_none() && crossed && linked && controls == 7);
    }
}

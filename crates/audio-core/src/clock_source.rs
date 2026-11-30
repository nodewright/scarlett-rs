//! Descriptor-side clock discovery for the observed Solo UAC2 topology.

use crate::SoloEndpoint;

/// Resolve an `AudioStreaming` terminal link in its function's complete UAC2
/// class-specific `AudioControl` block (header and entities only).
/// The caller supplies `bTerminalLink` from the selected altsetting on the
/// same attachment. Only the Solo's USB streaming terminal → single-input
/// selector → frequency-readable source path is supported. Returns `None`
/// for an unresolved, ambiguous or unsupported path.
#[must_use]
pub fn resolve_solo_clock_source(
    audio_control: &[u8],
    direction: SoloEndpoint,
    terminal_link: u8,
) -> Option<u8> {
    linked_source(audio_control, direction, terminal_link).map(|(id, _)| id)
}

/// Return the entity ID and bmControls from the same linked source.
pub(crate) fn linked_source(
    audio_control: &[u8],
    direction: SoloEndpoint,
    terminal_link: u8,
) -> Option<(u8, u8)> {
    let [9, 0x24, 1, 0, 2, _, low, high, _, entities @ ..] = audio_control else {
        return None;
    };
    if usize::from(u16::from_le_bytes([*low, *high])) != audio_control.len() {
        return None;
    }
    let terminal = unique_entity(entities, terminal_link)?;
    // wTerminalType = USB_STREAMING. In an output terminal bSourceID (the
    // signal source) precedes bCSourceID; it cannot select a clock.
    let selector = match (direction, terminal) {
        (SoloEndpoint::Playback, [17, _, 2, _, 1, 1, _, clock, ..])
        | (SoloEndpoint::Capture, [12, _, 3, _, 1, 1, _, _, clock, ..]) => *clock,
        _ => return None,
    };
    let [8, _, 11, _, 1, source, _, _] = unique_entity(entities, selector)? else {
        return None;
    };
    let [8, _, 10, _, _, controls, _, _] = unique_entity(entities, *source)? else {
        return None;
    };
    // Sampling Frequency Control occupies bits 1:0; 01 and 11 permit a read.
    (controls & 1 != 0).then_some((*source, *controls))
}

fn unique_entity(mut entities: &[u8], id: u8) -> Option<&[u8]> {
    let mut found = None;
    while !entities.is_empty() {
        let (entity, rest) = split_entity(entities)?;
        if entity[3] == id {
            if found.is_some() {
                return None;
            }
            found = Some(entity);
        }
        entities = rest;
    }
    found
}

fn split_entity(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (entity, rest) = bytes.split_at_checked(usize::from(*bytes.first()?))?;
    // Only UAC2 AC entity subtypes have an entity ID here. Other entities'
    // bodies are opaque, but their IDs share the same namespace.
    match entity {
        [_, 0x24, 2..=13, 1..=255, ..] => Some((entity, rest)),
        _ => None,
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn entity_step_requires_a_bounded_identified_descriptor() {
        let bytes = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        kani::assume(bytes.len() <= usize::from(u16::MAX));
        let valid = bytes.len() >= 4
            && bytes[0] >= 4
            && usize::from(bytes[0]) <= bytes.len()
            && bytes[1] == 0x24
            && (2..=13).contains(&bytes[2])
            && bytes[3] != 0;
        let step = split_entity(bytes);
        kani::assert(step.is_some() == valid, "exact UAC2 entity framing");
        if let Some((entity, rest)) = step {
            let length = usize::from(bytes[0]);
            kani::assert(
                entity.as_ptr() == bytes.as_ptr() && entity.len() == length,
                "entity is the exact prefix",
            );
            kani::assert(
                rest.as_ptr() == bytes[length..].as_ptr() && rest.len() == bytes.len() - length,
                "next scan starts at the descriptor boundary",
            );
            kani::cover!(length == 255 && bytes.len() == usize::from(u16::MAX));
        }
    }

    // A complete four-entity block. Vary all entity IDs and path links,
    // including unrelated signal routing, without assuming a connected graph.
    #[kani::proof]
    #[kani::unwind(5)]
    fn duplex_clock_paths_follow_only_matching_ids() {
        let source: u8 = kani::any();
        let selector: u8 = kani::any();
        let playback: u8 = kani::any();
        let capture: u8 = kani::any();
        let playback_clock: u8 = kani::any();
        let capture_clock: u8 = kani::any();
        let signal: u8 = kani::any();
        let pin: u8 = kani::any();
        let pins: u8 = kani::any();
        let controls: u8 = kani::any();
        #[rustfmt::skip] // one complete descriptor per line
        let block = [
            9, 0x24, 1, 0, 2, 8, 54, 0, 0,
            8, 0x24, 10, source, 3, controls, 0, 0,
            8, 0x24, 11, selector, pins, pin, 3, 0,
            17, 0x24, 2, playback, 1, 1, 0, playback_clock, 2, 0, 0, 0, 0, 0, 0, 0, 0,
            12, 0x24, 3, capture, 1, 1, 0, signal, capture_clock, 0, 0, 0,
        ];
        let direction: SoloEndpoint = kani::any();
        let link: u8 = kani::any();
        let (terminal, clock) = match direction {
            SoloEndpoint::Playback => (playback, playback_clock),
            SoloEndpoint::Capture => (capture, capture_clock),
        };
        let distinct = source != selector
            && source != playback
            && source != capture
            && selector != playback
            && selector != capture
            && playback != capture;
        let connected = distinct
            && source != 0
            && selector != 0
            && playback != 0
            && capture != 0
            && link == terminal
            && clock == selector
            && pins == 1
            && pin == source
            && controls & 1 != 0;
        let result = resolve_solo_clock_source(&block, direction, link);
        kani::assert(
            result == connected.then_some(source),
            "resolve only the linked readable source",
        );
        kani::cover!(result.is_some() && direction == SoloEndpoint::Playback);
        kani::cover!(
            result.is_some() && direction == SoloEndpoint::Capture && signal != capture_clock
        );
        kani::cover!(result.is_none() && signal == selector && capture_clock != selector);
    }
}

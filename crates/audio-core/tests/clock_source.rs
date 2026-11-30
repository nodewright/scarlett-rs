use audio_core::SoloEndpoint::{Capture, Playback};
use audio_core::clock_source::resolve_solo_clock_source;
use audio_core::solo_control::clock_frequency_request;

const CONFIG: &[u8] = include_bytes!("fixtures/solo-0645-config.bin");
const SOURCE: [u8; 8] = [8, 0x24, 10, 77, 3, 1, 0, 0];
const SELECTOR: [u8; 8] = [8, 0x24, 11, 254, 1, 77, 3, 0];
const CAPTURE: [u8; 12] = [12, 0x24, 3, 32, 1, 1, 0, 77, 254, 0, 0, 0];

fn ac(entities: &[&[u8]]) -> Vec<u8> {
    let mut bytes = vec![9, 0x24, 1, 0, 2, 8, 0, 0, 0];
    for entity in entities {
        bytes.extend_from_slice(entity);
    }
    let size = u16::try_from(bytes.len()).unwrap();
    bytes[6..8].copy_from_slice(&size.to_le_bytes());
    bytes
}

#[test]
fn both_stock_terminal_links_resolve_to_the_clock_frequency_target() {
    // Cached 0645 configuration: AC interface 0, its 119-byte class-specific
    // block, and bTerminalLink in each active altsetting's AS_GENERAL.
    let block = &CONFIG[26..145];
    for (direction, link) in [(Playback, CONFIG[166]), (Capture, CONFIG[221])] {
        let source = resolve_solo_clock_source(block, direction, link);
        assert_eq!(
            source,
            Some(0x29),
            "follow the streaming terminal clock link"
        );
        assert_eq!(
            source.and_then(|id| clock_frequency_request(CONFIG[19], id)),
            Some([0xa1, 1, 0, 1, 0, 0x29, 4, 0])
        );
    }
}

#[test]
fn order_independent_resolution_checks_the_entire_block() {
    let resolve = |entities: &[&[u8]]| resolve_solo_clock_source(&ac(entities), Capture, 32);
    assert_eq!(resolve(&[&CAPTURE, &SELECTOR, &SOURCE]), Some(77));
    assert_eq!(resolve(&[&SOURCE, &SELECTOR, &CAPTURE]), Some(77));
    for id in [32, 254, 77] {
        let colliding_unit = [6, 0x24, 6, id, 1, 0];
        assert_eq!(
            resolve(&[&CAPTURE, &SOURCE, &SELECTOR, &colliding_unit]),
            None
        );
    }
    let block = ac(&[&SOURCE, &CAPTURE, &SELECTOR]);
    assert_eq!(resolve_solo_clock_source(&block, Playback, 32), None);
    assert_eq!(resolve_solo_clock_source(&block, Capture, 0), None);
    assert_eq!(resolve_solo_clock_source(&block[1..], Capture, 32), None);
    for length in 0..block.len() {
        assert_eq!(
            resolve_solo_clock_source(&block[..length], Capture, 32),
            None
        );
    }
    for bad in [&[0][..], &[1], &[8, 0x24], &[9, 4, 3, 0, 0, 1, 1, 0x20, 0]] {
        assert_eq!(resolve(&[&SOURCE, &CAPTURE, &SELECTOR, bad]), None);
    }
}

#[test]
fn a_signal_source_unreadable_clock_or_ambiguous_selector_cannot_supply_the_rate() {
    let resolve = |terminal: &[u8], selector: &[u8], source: &[u8]| {
        resolve_solo_clock_source(&ac(&[source, terminal, selector]), Capture, 32)
    };
    let mut terminal = CAPTURE;
    terminal[8] = 0; // The signal source still names the readable clock.
    assert_eq!(resolve(&terminal, &SELECTOR, &SOURCE), None);
    terminal = CAPTURE;
    terminal[5] = 3; // physical output, not USB streaming
    assert_eq!(resolve(&terminal, &SELECTOR, &SOURCE), None);
    let mut source = SOURCE;
    for bits in [0, 2, 4, 6] {
        source[5] = bits;
        assert_eq!(resolve(&CAPTURE, &SELECTOR, &source), None);
    }
    let two_inputs = [9, 0x24, 11, 254, 2, 77, 78, 3, 0];
    assert_eq!(resolve(&CAPTURE, &two_inputs, &SOURCE), None);
    let mut selector = SELECTOR;
    selector[5] = 254;
    assert_eq!(resolve(&CAPTURE, &selector, &SOURCE), None);
}

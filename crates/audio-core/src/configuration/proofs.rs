use super::*;

// One iteration of the actual scanner, from any state. The public loop only
// feeds its returned suffix into the next iteration and aborts on error.
#[kani::proof]
#[kani::unwind(6)] // includes the harness's four-byte field comparison
fn each_step_advances_and_respects_scope() {
    // Kani models the allocation length and all its bytes symbolically.
    // Avoid materializing a separate 65,535-byte symbolic array per harness.
    let input = kani::arbitrary::any_slice_ref_unbounded::<u8>();
    kani::assume(input.len() <= usize::from(u16::MAX));
    let before: Streams = kani::any();
    let mut after = before;
    let Ok(tail) = after.consume(input) else {
        return;
    };

    let consumed = usize::from(input[0]);
    kani::assert(consumed >= 2 && consumed <= input.len(), "bounded progress");
    kani::assert(
        tail.len() == input.len() - consumed,
        "exact remaining length",
    );
    kani::assert(tail.as_ptr() == input[consumed..].as_ptr(), "exact suffix");

    if input[1] == 4 {
        kani::assert(consumed == 9, "complete interface descriptor");
        let expected = match (input[2], input[3]) {
            (1, 1) => Some(SoloEndpoint::Playback),
            (2, 1) => Some(SoloEndpoint::Capture),
            _ => None,
        };
        kani::assert(after.active == expected, "new interface replaces old scope");
    } else {
        kani::assert(
            after.active == before.active,
            "scope changes only on interfaces",
        );
    }

    // Quantify over either direction, including the inactive one.
    let direction: SoloEndpoint = kani::any();
    let (old, new) = match direction {
        SoloEndpoint::Playback => (before.playback, after.playback),
        SoloEndpoint::Capture => (before.capture, after.capture),
    };
    match (input[1], after.active == Some(direction)) {
        (4, true) => {
            kani::assert(
                old == Status::Absent && new == Status::Declared,
                "declare stream exactly once",
            );
            kani::assert(
                input[4..8] == [1, 1, 2, 0x20],
                "single-endpoint UAC2 streaming interface",
            );
        }
        (5, true) => {
            kani::assert(
                old == Status::Declared && new == Status::Found,
                "one endpoint per declared stream",
            );
            kani::assert(
                parse_solo_endpoint(&input[..consumed]) == Some(direction),
                "matching endpoint at boundary",
            );
        }
        _ => kani::assert(old == new, "unrelated descriptors preserve stream status"),
    }
    kani::cover!(input.len() == usize::from(u16::MAX) && consumed == 255);
    kani::cover!(old == Status::Absent && new == Status::Declared);
    kani::cover!(old == Status::Declared && new == Status::Found);
}

// Compose both scopes through the public API. Keep endpoint addresses fixed
// and vary both interface numbers/altsettings, the envelope and truncation.
#[kani::proof]
#[kani::unwind(6)]
fn duplex_requires_both_interface_scopes() {
    let mut config = [
        9, 2, 41, 0, 2, 1, 0, 128, 50, // configuration
        9, 4, 1, 1, 1, 1, 2, 0x20, 0, // playback alt
        7, 5, 1, 13, 200, 0, 1, // OUT
        9, 4, 2, 1, 1, 1, 2, 0x20, 0, // capture alt
        7, 5, 129, 13, 200, 0, 1, // IN
    ];
    let total: u16 = kani::any();
    config[2..4].copy_from_slice(&total.to_le_bytes());
    let length: usize = kani::any();
    kani::assume(length <= config.len());
    config[11] = kani::any();
    config[12] = kani::any();
    config[27] = kani::any();
    config[28] = kani::any();
    let result = validate_solo_streaming_endpoints(&config[..length]);
    let expected = length == config.len()
        && usize::from(total) == length
        && (config[11], config[12]) == (1, 1)
        && (config[27], config[28]) == (2, 1);
    kani::assert(
        result.is_ok() == expected,
        "exact duplex topology and total length",
    );
    kani::cover!(result.is_ok());
    kani::cover!(result == Err(Malformed));
    kani::cover!(result == Err(UnsupportedStreams));
}

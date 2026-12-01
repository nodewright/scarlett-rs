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
    let step = after.consume(input);
    if input.get(1) == Some(&11) {
        let valid = input[0] == 8 && input.len() >= 8;
        kani::assert(
            match step {
                Ok(_) => valid,
                Err(Malformed) => !valid,
                Err(UnsupportedStreams) => false,
            },
            "an association has exactly eight available descriptor bytes or is malformed",
        );
    }
    let Ok(tail) = step else {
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
    } else if input[1] == 11 {
        kani::assert(
            after.active.is_none(),
            "an association ends either stream scope",
        );
        kani::cover!(before.active.is_some() && after.active.is_none());
    } else {
        kani::assert(
            after.active == before.active,
            "non-interface and non-association descriptors preserve scope",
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
                old.endpoint == Status::Absent && new.endpoint == Status::Declared,
                "declare stream exactly once",
            );
            kani::assert(
                input[4..8] == [1, 1, 2, 0x20],
                "single-endpoint UAC2 streaming interface",
            );
        }
        (5, true) => {
            kani::assert(
                old.endpoint == Status::Declared && new.endpoint == Status::Found,
                "one endpoint per declared stream",
            );
            kani::assert(
                parse_solo_endpoint(&input[..consumed]) == Some(direction),
                "matching endpoint at boundary",
            );
        }
        _ => kani::assert(
            old.endpoint == new.endpoint,
            "unrelated descriptors preserve endpoint status",
        ),
    }
    let scoped_cs = after.active == Some(direction) && input[1] == 0x24;
    kani::assert(
        !scoped_cs || consumed >= 3,
        "class-specific interface descriptor has a subtype",
    );
    let general = scoped_cs && consumed >= 3 && input[2] == 1;
    let type_i = scoped_cs && consumed >= 3 && input[2] == 2;
    if general {
        kani::assert(
            old.terminal_link.is_none()
                && consumed == 16
                && input[5] == 1
                && u32::from_le_bytes([input[6], input[7], input[8], input[9]]) == 1
                && input[10] == 2,
            "unique stereo Type I PCM general descriptor",
        );
    }
    if type_i {
        kani::assert(
            !old.type_i && consumed == 6 && input[3..6] == [1, 4, 24],
            "unique Type I descriptor for 24 bits in four bytes",
        );
    }
    kani::assert(
        new.terminal_link
            == (if general {
                Some(input[3])
            } else {
                old.terminal_link
            })
            && new.type_i == (old.type_i || type_i),
        "only the matching descriptor in this interface supplies its format",
    );
    kani::cover!(input.len() == usize::from(u16::MAX) && consumed == 255);
    kani::cover!(old.endpoint == Status::Absent && new.endpoint == Status::Declared);
    kani::cover!(old.endpoint == Status::Declared && new.endpoint == Status::Found);
    kani::cover!(general);
    kani::cover!(type_i);
}

// Compose both scopes through the public API. Keep endpoint addresses fixed
// and vary both interface numbers/altsettings, format subtypes, the envelope and truncation.
#[kani::proof]
#[kani::unwind(9)] // eight descriptors after the configuration header
fn duplex_requires_both_interface_scopes() {
    let mut config = [
        9, 2, 85, 0, 2, 1, 0, 128, 50, // configuration
        9, 4, 1, 1, 1, 1, 2, 0x20, 0, // playback alt
        16, 0x24, 1, 2, 4, 1, 1, 0, 0, 0, 2, 0, 0, 0, 0, 15, // AS_GENERAL
        6, 0x24, 2, 1, 4, 24, // FORMAT_TYPE
        7, 5, 1, 13, 200, 0, 1, // OUT
        9, 4, 2, 1, 1, 1, 2, 0x20, 0, // capture alt
        16, 0x24, 1, 22, 4, 1, 1, 0, 0, 0, 2, 0, 0, 0, 0, 17, // AS_GENERAL
        6, 0x24, 2, 1, 4, 24, // FORMAT_TYPE
        7, 5, 129, 13, 200, 0, 1, // IN
    ];
    let total: u16 = kani::any();
    config[2..4].copy_from_slice(&total.to_le_bytes());
    let length: usize = kani::any();
    kani::assume(length <= config.len());
    config[11] = kani::any();
    config[12] = kani::any();
    config[49] = kani::any();
    config[50] = kani::any();
    config[20] = kani::any();
    config[36] = kani::any();
    config[58] = kani::any();
    config[74] = kani::any();
    let result = validate_solo_streaming_endpoints(&config[..length]);
    let expected = length == config.len()
        && usize::from(total) == length
        && (config[11], config[12]) == (1, 1)
        && (config[49], config[50]) == (2, 1)
        && (config[20], config[36], config[58], config[74]) == (1, 2, 1, 2);
    kani::assert(
        result.is_ok() == expected,
        "exact duplex topology, format declarations and total length",
    );
    kani::cover!(result.is_ok());
    kani::cover!(result == Err(Malformed));
    kani::cover!(result == Err(UnsupportedStreams));
}

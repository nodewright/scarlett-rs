use audio_core::solo_control::{
    ClockFrequencyWrite, clock_frequency_write, decode_solo_clock_rate,
};
use audio_core::{SoloEndpoint, solo_configuration_clock};

#[test]
fn encode_the_rate_for_the_clock_source_resolved_from_the_solo() {
    let configuration = include_bytes!("fixtures/solo-0645-config.bin");
    for direction in [SoloEndpoint::Playback, SoloEndpoint::Capture] {
        let target = solo_configuration_clock(configuration, direction).unwrap();
        for (rate, data) in [
            (44_100, [0x44, 0xac, 0, 0]),
            (48_000, [0x80, 0xbb, 0, 0]),
            (88_200, [0x88, 0x58, 1, 0]),
            (96_000, [0x00, 0x77, 1, 0]),
            (176_400, [0x10, 0xb1, 2, 0]),
            (192_000, [0x00, 0xee, 2, 0]),
        ] {
            let request = clock_frequency_write(
                target.control_interface,
                target.source_id,
                target.source_controls,
                rate,
            );
            assert_eq!(
                request,
                Some(ClockFrequencyWrite {
                    setup: [0x21, 1, 0, 1, 0, 0x29, 4, 0],
                    data
                }),
                "encode a class OUT request and the requested Solo rate for the resolved source"
            );
            assert_eq!(decode_solo_clock_rate(&request.unwrap().data), Some(rate));
        }
    }
}

#[test]
fn require_read_write_frequency_control_on_a_nonzero_source() {
    for controls in 0..=u8::MAX {
        let write = clock_frequency_write(3, 0x52, controls, 96_000);
        match controls & 3 {
            3 => assert_eq!(
                write,
                Some(ClockFrequencyWrite {
                    setup: [0x21, 1, 0, 1, 3, 0x52, 4, 0],
                    data: [0, 0x77, 1, 0],
                })
            ),
            _ => assert_eq!(write, None),
        }
    }
    assert_eq!(clock_frequency_write(3, 0, 7, 48_000), None);
    for unsupported in [0, 44_099, 48_001, 64_000, u32::MAX] {
        assert_eq!(clock_frequency_write(3, 0x52, 7, unsupported), None);
    }
}

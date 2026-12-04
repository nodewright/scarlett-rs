use audio_core::clock_exchange::ClockReader;
use audio_core::control_dispatch::{GetInfoError, SoloInfoSource, get_info};
use audio_core::packing::UrbPacking;
use audio_core::{SoloEndpoint, SoloStreamClock, solo_configuration_clock};
use audio_proto::{DeviceCaps, device_info::DeviceInfo};

struct Reader<'a> {
    calls: Vec<[u8; 8]>,
    reply: Result<&'a [u8], i32>,
}

impl ClockReader for Reader<'_> {
    type Error = i32;

    fn read(&mut self, setup: [u8; 8]) -> Result<&[u8], i32> {
        self.calls.push(setup);
        self.reply
    }
}

fn live<'a, 'b>(reader: &'a mut Reader<'b>) -> SoloInfoSource<'a, Reader<'b>> {
    SoloInfoSource {
        usb_ids: (0x1235, 0x8211),
        high_speed: true,
        caps: DeviceCaps(0x8000_0000_0000_0005),
        active_clock: solo_configuration_clock(
            include_bytes!("fixtures/solo-0645-config.bin"),
            SoloEndpoint::Capture,
        ),
        active_packing: Some(UrbPacking::Two),
        active_period_frames: Some(32),
        reader,
    }
}

#[test]
fn get_info_reads_the_active_source_and_reports_established_fields() {
    for hz in [44_100u32, 48_000, 88_200, 96_000, 176_400, 192_000] {
        let bytes = hz.to_le_bytes();
        let mut io = Reader {
            calls: vec![],
            reply: Ok(&bytes),
        };
        let wire = get_info(Some(live(&mut io))).unwrap();
        let fields = DeviceInfo::decode(wire.as_bytes()).unwrap();
        assert_eq!(
            fields.rate_hz,
            Some(hz),
            "GET_INFO must report the active source frequency readback"
        );
        assert_eq!(fields.transport, 1);
        assert_eq!(fields.usb_ids, Some((0x1235, 0x8211)));
        assert_eq!(fields.caps, DeviceCaps(0x8000_0000_0000_0005));
        assert_eq!(fields.nr_packs, Some(2));
        assert_eq!(fields.period_frames, Some(32));
        assert_eq!(io.calls, [[0xa1, 1, 0, 1, 0, 0x29, 4, 0]]);
    }
}

#[test]
fn absent_or_foreign_attachment_cannot_supply_info_or_issue_a_read() {
    assert_eq!(
        get_info::<Reader<'_>>(None).err(),
        Some(GetInfoError::Disconnected)
    );
    for (vid, pid, hs) in [
        (0x1235, 0x8211, false),
        (0x1234, 0x8211, true),
        (0x1235, 0x8210, true),
    ] {
        let mut io = Reader {
            calls: vec![],
            reply: Err(-19),
        };
        let source = SoloInfoSource {
            usb_ids: (vid, pid),
            high_speed: hs,
            ..live(&mut io)
        };
        assert_eq!(
            get_info(Some(source)).err(),
            Some(GetInfoError::UnsupportedDevice),
            "reject an unmatched device before returning Solo information"
        );
        assert_eq!(io.calls, [] as [[u8; 8]; 0]);
    }
}

#[test]
fn unavailable_clock_does_not_invent_or_erase_independent_settings() {
    for clock in [
        None,
        Some(SoloStreamClock {
            control_interface: 0,
            source_id: 0x29,
            source_controls: 4,
        }),
    ] {
        let mut io = Reader {
            calls: vec![],
            reply: Err(-19),
        };
        let source = SoloInfoSource {
            active_clock: clock,
            active_packing: None,
            active_period_frames: Some(0),
            ..live(&mut io)
        };
        let wire = get_info(Some(source)).unwrap();
        let fields = DeviceInfo::decode(wire.as_bytes()).unwrap();
        assert_eq!(
            (fields.rate_hz, fields.nr_packs, fields.period_frames),
            (None, None, Some(0))
        );
        assert_eq!(io.calls, [] as [[u8; 8]; 0]);
    }
    for reply in [&[][..], &[0x80, 0xbb, 0], &64_000_u32.to_le_bytes()] {
        let mut io = Reader {
            calls: vec![],
            reply: Ok(reply),
        };
        let source = SoloInfoSource {
            active_period_frames: None,
            ..live(&mut io)
        };
        let wire = get_info(Some(source)).unwrap();
        let fields = DeviceInfo::decode(wire.as_bytes()).unwrap();
        assert_eq!(
            (fields.rate_hz, fields.nr_packs, fields.period_frames),
            (None, Some(2), None),
            "an unavailable rate must not erase the active packing"
        );
        assert_eq!(io.calls.len(), 1);
    }
    let mut io = Reader {
        calls: vec![],
        reply: Err(-19),
    };
    assert_eq!(
        get_info(Some(live(&mut io))).err(),
        Some(GetInfoError::Clock(-19))
    );
    assert_eq!(io.calls.len(), 1);
}

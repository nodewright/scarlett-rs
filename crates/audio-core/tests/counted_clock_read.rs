use audio_core::SoloStreamClock;
use audio_core::clock_exchange::{ClockReadError, ClockReader, CountedClockReader};
use audio_core::control_dispatch::{SoloInfoSource, get_info};
use audio_proto::{DeviceCaps, device_info::DeviceInfo};

const CUR: [u8; 8] = [0xa1, 1, 0, 1, 0, 0x29, 4, 0];

#[test]
fn short_frequency_reply_cannot_reuse_a_previous_rate_in_get_info() {
    let hz = 96_000_u32.to_le_bytes();
    let mut scratch = [0; 8];
    let mut calls = 0;
    let mut reader = CountedClockReader::new(0, &mut scratch, |setup, buf| {
        calls += 1;
        assert_eq!(setup, CUR);
        assert_eq!(buf.len(), 4);
        let count = if calls == 1 { 4 } else { 1 };
        buf[..count].copy_from_slice(&hz[..count]);
        Ok::<_, i32>(count)
    });
    for want in [Some(96_000), None] {
        let info = get_info(Some(SoloInfoSource {
            usb_ids: (0x1235, 0x8211),
            high_speed: true,
            caps: DeviceCaps(0),
            active_clock: Some(SoloStreamClock {
                control_interface: 0,
                source_id: 0x29,
                source_controls: 7,
            }),
            active_packing: None,
            active_period_frames: Some(32),
            reader: &mut reader,
        }))
        .unwrap();
        let fields = DeviceInfo::decode(info.as_bytes()).unwrap();
        assert_eq!(
            fields.rate_hz, want,
            "only the completed bytes can establish the rate"
        );
        assert_eq!(fields.period_frames, Some(32));
    }
    assert_eq!(calls, 2);
}

#[test]
fn reject_wrong_setup_or_insufficient_capacity_before_calling_backend() {
    let mut calls = 0;
    let mut scratch = [0; 8];
    let mut reader = CountedClockReader::new(0, &mut scratch, |_, _| {
        calls += 1;
        Ok::<_, i32>(0)
    });
    for (offset, value, error) in [
        (0, 0x21, ClockReadError::InvalidSetup),
        (0, 0x81, ClockReadError::InvalidSetup),
        (0, 0xa2, ClockReadError::InvalidSetup),
        (4, 1, ClockReadError::InvalidSetup),
        (6, 0, ClockReadError::InvalidSetup),
        (6, 9, ClockReadError::BufferTooSmall),
        (7, 1, ClockReadError::BufferTooSmall),
    ] {
        let mut setup = CUR;
        setup[offset] = value;
        assert_eq!(
            reader.read(setup),
            Err(error),
            "invalid clock read must be rejected before I/O"
        );
    }
    assert_eq!(calls, 0);
}

#[test]
fn overreported_count_is_not_a_valid_reply_even_when_scratch_has_room() {
    let mut scratch = [0; 8];
    for actual in [5, 8, usize::MAX] {
        let mut reader = CountedClockReader::new(0, &mut scratch, |_, _| Ok::<_, i32>(actual));
        assert_eq!(
            reader.read(CUR),
            Err(ClockReadError::InvalidCount),
            "completed count must fit the requested data stage"
        );
    }
}

#[test]
fn large_request_forwards_the_setup_and_returns_only_the_completed_prefix() {
    // RANGE can need more than one length byte. Preserve the entity in wIndex.
    let setup = [0xa1, 2, 0, 1, 5, 0x2a, 2, 1];
    for completion in [Ok(0), Ok(1), Ok(258), Err(-32)] {
        let mut scratch = [0x99; 260];
        let mut calls = 0;
        let mut reader = CountedClockReader::new(5, &mut scratch, |seen, buf| {
            calls += 1;
            assert_eq!(seen, setup);
            assert_eq!(buf.len(), 258);
            if let Ok(n) = completion {
                buf[..n].fill(0x5a);
            }
            completion
        });
        assert_eq!(
            reader.read(setup),
            completion
                .map(|n| &[0x5a; 258][..n])
                .map_err(ClockReadError::Backend)
        );
        assert_eq!(scratch[258..], [0x99; 2]);
        assert_eq!(calls, 1);
    }
}

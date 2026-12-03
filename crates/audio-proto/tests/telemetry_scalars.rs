use audio_proto::telemetry_read::{ClockReadings, StableTelemetry, StreamCounts};

fn page(valid: u32) -> [u8; 4096] {
    let mut b = [0; 4096];
    b[..4].copy_from_slice(b"SRCS");
    b[6] = 1;
    b[8..12].copy_from_slice(&272_u32.to_le_bytes());
    b[36..40].copy_from_slice(&valid.to_le_bytes());
    b
}

#[test]
fn direction_and_epoch_do_not_substitute_for_attachment_counts() {
    let mut b = page(0xffff_e809); // RX, playback epoch, capture lifetime + future bits
    b[48..64].fill(0xa5);
    b[64..72].copy_from_slice(&0x0102_0304_0506_0708_u64.to_le_bytes());
    b[256..264].copy_from_slice(&u64::MAX.to_le_bytes());
    b[264..272].fill(0x5a);
    let view = StableTelemetry::from_copy(0, &b, 0).unwrap();
    assert_eq!(
        view.capture_counts(),
        StreamCounts {
            completed_urbs: Some(0),
            epoch_xruns: None,
            lifetime_xruns: Some(u64::MAX),
        },
        "capture lifetime xruns survive without a valid capture epoch count"
    );
    assert_eq!(
        view.playback_counts(),
        StreamCounts {
            completed_urbs: None,
            epoch_xruns: Some(0x0102_0304_0506_0708),
            lifetime_xruns: None,
        }
    );
}

#[test]
fn nominal_feedback_does_not_establish_a_measured_rate() {
    let mut b = page(0xffff_fec0); // drift and nominal, not measured
    b[232..236].copy_from_slice(&i32::MIN.to_le_bytes());
    b[236..240].copy_from_slice(&0x8001_0023_u32.to_le_bytes());
    b[240..244].fill(0xff);
    let view = StableTelemetry::from_copy(0, &b, 0).unwrap();
    assert_eq!(
        view.clock_readings(),
        ClockReadings {
            drift_millippm: Some(i32::MIN),
            nominal_q16_16: Some(0x8001_0023),
            measured_q16_16: None,
        },
        "read signed drift and nominal feedback without manufacturing a measurement"
    );
    b[36..40].copy_from_slice(&256_u32.to_le_bytes());
    b[240..244].fill(0);
    assert_eq!(
        StableTelemetry::from_copy(0, &b, 0)
            .unwrap()
            .clock_readings(),
        ClockReadings {
            drift_millippm: None,
            nominal_q16_16: None,
            measured_q16_16: Some(0),
        }
    );
}

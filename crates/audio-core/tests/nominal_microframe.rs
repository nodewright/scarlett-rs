use audio_core::solo_nominal_q16_16;
use audio_proto::{
    telemetry_page::{DriverState, TelemetryMetrics, TelemetryPage},
    telemetry_read::{ClockReadings, StableTelemetry},
};

#[test]
fn nominal_clock_preserves_fractional_frames_without_claiming_measurement() {
    let mut page = TelemetryPage {
        bytes: [0xff; 4096],
    };
    for (index, (rate, expected)) in [
        (44_100, Some(361_267)),
        (48_000, Some(393_216)),
        (88_200, Some(722_534)),
        (96_000, Some(786_432)),
        (176_400, Some(1_445_069)),
        (192_000, Some(1_572_864)),
        (0, None),
        (44_101, None),
        (u32::MAX, None),
    ]
    .into_iter()
    .enumerate()
    {
        let metrics = TelemetryMetrics {
            nominal_q16_16: solo_nominal_q16_16(rate),
            ..Default::default()
        };
        let generation = 2 * (index as u64 + 1);
        assert!(page.encode(generation, 0, DriverState::Prepared, &metrics));
        let view = StableTelemetry::from_copy(generation, &page.bytes, generation).unwrap();
        assert_eq!(
            view.clock_readings(),
            ClockReadings {
                nominal_q16_16: expected,
                measured_q16_16: None,
                drift_millippm: None,
            },
            "publish the closest nominal Q16.16 value for {rate} Hz"
        );
    }
}

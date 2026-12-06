use audio_core::input_peaks::InputPeakWindow;
use audio_proto::telemetry_page::{DriverState, TelemetryMetrics, TelemetryPage};
use audio_proto::telemetry_read::StableTelemetry;

#[test]
fn published_peaks_retain_each_inputs_maximum_only_for_that_window() {
    let mut peaks = InputPeakWindow::default();
    let mut page = TelemetryPage {
        bytes: [0xa5; 4096],
    };
    let mut publish = |window: &mut InputPeakWindow, generation, epoch| {
        let metrics = TelemetryMetrics {
            peaks: window.take(),
            ..Default::default()
        };
        assert!(page.encode(generation, epoch, DriverState::Running, &metrics));
        StableTelemetry::from_copy(generation, &page.bytes, generation)
            .unwrap()
            .input_peaks_q31()
    };
    assert_eq!(publish(&mut peaks, 2, 0), [None, None]);
    peaks.record([Some(-123_456), Some(7)]);
    peaks.record([Some(98_765), Some(i32::MIN)]);
    peaks.record([None, Some(-9)]);
    assert_eq!(
        publish(&mut peaks, 4, 0),
        [Some(123_456), Some(i32::MAX as u32)],
        "publish the largest magnitude independently for each input"
    );
    peaks.record([None, Some(0)]);
    assert_eq!(publish(&mut peaks, 6, 0), [None, Some(0)]);
    peaks.record([Some(i32::MAX), None]);
    let _old_epoch = peaks.take();
    assert_eq!(publish(&mut peaks, 8, 1), [None, None]);
    peaks.record([Some(0), None]);
    assert_eq!(publish(&mut peaks, 10, 1), [Some(0), None]);
}

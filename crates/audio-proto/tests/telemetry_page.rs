use audio_proto::telemetry_page::{DriverState, TelemetryMetrics, TelemetryPage};

#[test]
fn stable_page_replaces_old_bytes_and_marks_only_available_metrics() {
    let mut page = TelemetryPage {
        bytes: [0xa5; 4096],
    };
    let metrics = TelemetryMetrics {
        rx_urbs: Some(0),
        nominal_q16_16: Some(6 << 16),
        peaks: [None, Some(u32::MAX)],
        lifetime_capture_xruns: Some(0x1020_3040_5060_7080),
        ..Default::default()
    };
    assert!(
        page.encode(0x102, 3, DriverState::Stopping, &metrics),
        "encode a stable telemetry image over poisoned storage"
    );
    let mut v1 = [0; 4096];
    v1[..16].copy_from_slice(&[
        0x53, 0x52, 0x43, 0x53, 0, 0, 1, 0, 0x10, 1, 0, 0, 0, 0, 0, 0,
    ]);
    v1[16..18].copy_from_slice(&[2, 1]);
    v1[24] = 3;
    v1[32] = 8; // Stopping is not the fifth transition index.
    v1[36..38].copy_from_slice(&[0x81, 0x0c]); // RX, nominal, input 2, lifetime capture
    v1[238] = 6;
    v1[248..252].copy_from_slice(&[255, 255, 255, 127]);
    v1[256..264].copy_from_slice(&[0x80, 0x70, 0x60, 0x50, 0x40, 0x30, 0x20, 0x10]);
    assert_eq!(page.bytes.as_slice(), v1);
    assert!(!page.encode(3, 4, DriverState::Detached, &TelemetryMetrics::default()));
    assert_eq!(page.bytes.as_slice(), v1);
}

use audio_proto::telemetry_read::StableTelemetry;

#[test]
fn v1_reader_requires_the_same_even_generation_across_the_copy() {
    let mut page = [0; 4096];
    page[..16].copy_from_slice(&[
        0x53, 0x52, 0x43, 0x53, 0, 0, 1, 0, 0x10, 1, 0, 0, 0, 0, 0, 0,
    ]);
    let generation = 0x1122_3344_5566_7788_u64;
    page[16..24].copy_from_slice(&generation.to_le_bytes());
    page[24..32].copy_from_slice(&0xf1e2_d3c4_b5a6_9788_u64.to_le_bytes());
    page[32] = 4;
    page[36] = 32;
    page[224..232].copy_from_slice(&0x0102_0304_0506_0708_u64.to_le_bytes());

    assert!(
        StableTelemetry::from_copy(generation, &page, generation + (1 << 32)).is_none(),
        "reject two different even generations around one telemetry copy"
    );
    let view = StableTelemetry::from_copy(generation, &page, generation).unwrap();
    assert_eq!(view.generation(), generation);
    assert_eq!(view.reset_epoch(), 0xf1e2_d3c4_b5a6_9788);
    assert_eq!(view.driver_state_code(), 4);
    let mut expected = [0; 16];
    expected[15] = 0x0102_0304_0506_0708;
    assert_eq!(view.rx_jitter_counts(), Some(expected));
}

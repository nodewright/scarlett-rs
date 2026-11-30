use audio_core::capture_packet_range;

#[test]
fn capture_requires_enough_writable_ring_bytes_for_the_whole_packet() {
    assert_eq!(
        capture_packet_range(32, 200, 8, 200, 232, 199),
        None,
        "reject the whole capture packet when the ring grant is one byte short"
    );
    assert_eq!(
        capture_packet_range(32, 200, 8, 200, 232, 200),
        Some(32..232)
    );
    assert_eq!(capture_packet_range(232, 0, 8, 200, 232, 0), Some(232..232));
    assert_eq!(capture_packet_range(32, 200, 8, 200, 231, usize::MAX), None);
    assert_eq!(capture_packet_range(0, 7, 8, 200, 232, 200), None);
}

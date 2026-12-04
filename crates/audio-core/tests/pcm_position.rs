use audio_core::pcm_position::PcmPosition;

#[test]
fn period_phase_is_independent_of_physical_buffer_wrap() {
    let mut progress = PcmPosition::new(10, 4).unwrap();
    assert_eq!(progress.position(), 0);
    for (frames, offset, notify) in [
        (3, 3, false),
        (0, 3, false),
        (6, 9, true),
        (2, 1, false),
        (1, 2, true),
        (20, 2, true),
        (3, 5, false),
        (1, 6, true),
    ] {
        let elapsed = progress.complete(frames);
        assert_eq!(
            (progress.position(), elapsed),
            (offset, notify),
            "completed periods must survive a nonintegral buffer wrap"
        );
    }
}

#[test]
fn geometry_and_full_width_batches() {
    for (buffer, period) in [(0, 0), (0, 1), (10, 0), (7, 8)] {
        assert!(PcmPosition::new(buffer, period).is_none());
    }
    for (buffer, period) in [(1, 1), (8, 8), (17, 1), (u32::MAX, u32::MAX - 1)] {
        let mut progress = PcmPosition::new(buffer, period).unwrap();
        let mut total = 0u64;
        for batch in [0, u32::MAX - 1, u32::MAX, 1, 0, u32::MAX] {
            let before = total / u64::from(period);
            total += u64::from(batch);
            assert_eq!(
                progress.complete(batch),
                total / u64::from(period) != before
            );
            assert_eq!(u64::from(progress.position()), total % u64::from(buffer));
        }
    }
}

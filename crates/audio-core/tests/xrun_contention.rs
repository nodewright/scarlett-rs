use audio_core::xruns::XrunTally;

#[test]
fn recording_during_resets_preserves_the_final_event_total() {
    const EVENTS: u64 = 10_000;
    let mut tally = XrunTally::default();
    let (events, mut publisher) = tally.split();
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                for _ in 0..EVENTS {
                    events.record();
                }
            });
        }
        let mut previous = 0;
        for _ in 0..EVENTS {
            publisher.reset();
            let sample = publisher.sample();
            assert!(sample.epoch <= sample.lifetime);
            assert!(sample.lifetime >= previous);
            previous = sample.lifetime;
        }
    });
    publisher.reset();
    let final_counts = publisher.sample();
    assert_eq!(final_counts.epoch, 0);
    assert_eq!(final_counts.lifetime, 2 * EVENTS);
}

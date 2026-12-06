use audio_core::xruns::{XrunCounts, XrunTally};

#[test]
fn reset_retains_an_xrun_that_was_never_sampled() {
    let mut tally = XrunTally::default();
    let (events, mut publisher) = tally.split();
    assert_eq!(
        publisher.sample(),
        XrunCounts {
            epoch: 0,
            lifetime: 0
        }
    );
    events.record();
    publisher.reset();
    assert_eq!(
        publisher.sample(),
        XrunCounts {
            epoch: 0,
            lifetime: 1
        },
        "reset must retire the unsampled event into the attachment total"
    );
    publisher.reset();
    events.record();
    assert_eq!(
        publisher.sample(),
        XrunCounts {
            epoch: 1,
            lifetime: 2
        }
    );
    let (_, publisher) = tally.split();
    assert_eq!(
        publisher.sample(),
        XrunCounts {
            epoch: 1,
            lifetime: 2
        }
    );
}

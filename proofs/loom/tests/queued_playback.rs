//! Can a peer observe retired playback frames before the backend accepts?
#![forbid(unsafe_code)]

use audio_core::{
    SoloPlaybackClock,
    packing::UrbPacking,
    playback_submission::SoloPlaybackStream,
    spsc::{FrameEnds, SequenceCell},
};
use loom::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
use std::sync::{Mutex, atomic::AtomicU64};

struct Position(Arc<AtomicU32>);

impl SequenceCell for Position {
    fn acquire(&self) -> u32 {
        self.0.load(Ordering::Acquire)
    }

    fn release(&self, sequence: u32) {
        self.0.store(sequence, Ordering::Release);
    }
}

fn check(accept: bool) -> (usize, usize) {
    let counts = std::sync::Arc::new(Mutex::new((0, 0)));
    let outcomes = counts.clone();
    let mut model = loom::model::Builder::new();
    model.max_threads = 2;
    model.max_branches = 256;
    model.preemption_bound = None;
    model.max_duration = None;
    model.max_permutations = None;
    model.checkpoint_file = None;
    model.expect_explicit_explore = false;
    model.check(move || {
        let sequence = u32::MAX - 2;
        let head = Arc::new(AtomicU32::new(0));
        let mut reader_position = Position(Arc::clone(&head));
        let mut writer_position = Position(Arc::new(AtomicU32::new(0)));
        // Only the submitter touches the prepared payload in this check. The
        // concurrent observer reads the head and a relaxed acceptance marker.
        let mut slots = [const { AtomicU64::new(0) }; 6];
        let mut ends = FrameEnds::start(
            &mut reader_position,
            &mut writer_position,
            &mut slots,
            sequence,
        )
        .unwrap();
        assert!(ends.producer.try_write(&[[11; 8]; 6]));
        let mut stream = SoloPlaybackStream::with_consumer(
            SoloPlaybackClock::new(48_000, 48).unwrap(),
            ends.consumer,
            UrbPacking::One,
        );
        let accepted = Arc::new(AtomicBool::new(false));
        let marker = Arc::clone(&accepted);
        let observer = loom::thread::spawn(move || {
            let observed = head.load(Ordering::Acquire);
            if observed == sequence {
                return false;
            }
            assert_eq!(observed, sequence.wrapping_add(6));
            assert!(
                marker.load(Ordering::Relaxed),
                "retirement visible before backend acceptance"
            );
            true
        });
        let result = stream.submit_queued(&mut [[0; 8]; 6], |lengths, data| {
            assert_eq!(lengths, &[48]);
            assert_eq!(data, &[[11; 8]; 6]);
            if accept {
                accepted.store(true, Ordering::Relaxed);
                Ok(())
            } else {
                Err(())
            }
        });
        assert_eq!(result.is_ok(), accept);
        assert_eq!(
            reader_position.acquire(),
            if accept {
                sequence.wrapping_add(6)
            } else {
                sequence
            }
        );
        let seen = observer.join().unwrap();
        let mut counts = outcomes.lock().unwrap();
        if seen {
            counts.1 += 1;
        } else {
            counts.0 += 1;
        }
    });
    *counts.lock().unwrap()
}

fn main() {
    let (unchanged, premature) = check(false);
    assert!(unchanged > 0 && premature == 0);
    let (old, retired) = check(true);
    assert!(old > 0 && retired > 0);
    println!(
        "Playback head observations: {unchanged} refused, {old} not yet visible, {retired} retired after acceptance"
    );
}

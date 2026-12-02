//! Exercise the production transfers and cell adapter against Loom atomics.
#![forbid(unsafe_code)]

use audio_core::ring::{self, ConsumerCursor, ProducerCursor};
use loom::sync::{Arc, atomic};
use std::sync::Mutex;

#[path = "../../../crates/audio-core/src/spsc/cells.rs"]
mod cells;
use cells::{FrameSlot, SequenceCell};
#[path = "../../../crates/audio-core/src/spsc/endpoint.rs"]
mod endpoint;
use endpoint::Endpoint;

struct CheckedSlot {
    payload: atomic::AtomicU64,
    was_read: atomic::AtomicBool,
}

impl FrameSlot for CheckedSlot {
    type Frame = [u8; 8];

    fn read(&self) -> Self::Frame {
        let frame = self.payload.read();
        self.was_read.store(true, atomic::Ordering::Relaxed);
        frame
    }

    fn write(&self, frame: Self::Frame) {
        assert!(
            self.was_read.load(atomic::Ordering::Relaxed),
            "early slot reuse"
        );
        self.payload.write(frame);
    }
}

fn main() {
    let counts = std::sync::Arc::new(Mutex::new([0; 3]));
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
        // Initially full, FIFO order slot 1 then slot 0. No synchronizing
        // operations other than the production handoff during the attempts.
        let state = Arc::new((
            atomic::AtomicU32::new(u32::MAX - 2),
            atomic::AtomicU32::new(u32::MAX),
            [12, 11].map(|n| CheckedSlot {
                payload: atomic::AtomicU64::new(u64::from_le_bytes([n; 8])),
                was_read: atomic::AtomicBool::new(false),
            }),
        ));
        let producer_state = Arc::clone(&state);
        let writer = loom::thread::spawn(move || {
            let (head, tail, slots) = &*producer_state;
            let mut writer = Endpoint::new(
                head,
                tail,
                slots,
                2,
                ProducerCursor {
                    sequence: u32::MAX,
                    slot: 1,
                },
            );
            writer.try_write(&[[21; 8], [22; 8]])
        });
        let (head, tail, slots) = &*state;
        let mut reader = Endpoint::new(
            head,
            tail,
            slots,
            2,
            ConsumerCursor {
                sequence: u32::MAX - 2,
                slot: 1,
            },
        );
        let mut pair = [[0; 8]; 2];
        assert!(reader.try_read(&mut pair));
        assert_eq!(pair, [[11; 8], [12; 8]]);
        let seen = reader.try_read(&mut pair);
        if seen {
            assert_eq!(pair, [[21; 8], [22; 8]], "whole published packet visible");
        } else {
            assert_eq!(pair, [[11; 8], [12; 8]]);
        }
        let published = writer.join().unwrap();
        assert!(!seen || published);
        outcomes.lock().unwrap()[usize::from(published) + usize::from(seen)] += 1;
    });
    let [full, unseen, delivered] = *counts.lock().unwrap();
    assert!(full > 0 && unseen > 0 && delivered > 0);
    println!("CPU FIFO executions: {full} full, {unseen} unseen, {delivered} delivered");
}

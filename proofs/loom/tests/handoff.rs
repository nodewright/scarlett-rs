//! Bounded handoff model: one full slot, one producer refill attempt and
//! two consumer read attempts. Range decisions call the production methods.
#![forbid(unsafe_code)]

use audio_core::ring::{ConsumerCursor, ProducerCursor};
use loom::model::Builder;
use loom::sync::Arc;
use loom::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use loom::thread;
use std::sync::{Arc as HostArc, Mutex};

struct Ring {
    head: AtomicU32,
    tail: AtomicU32,
    payload: [AtomicU32; 1],
    read_finished: AtomicBool,
}

fn try_refill(ring: &Ring) -> bool {
    let producer = ProducerCursor {
        sequence: u32::MAX,
        slot: 0,
    };
    let Some(write) = producer.plan_write(ring.head.load(Ordering::Acquire), 1, 1) else {
        return false;
    };
    assert!(
        ring.read_finished.load(Ordering::Relaxed),
        "reuse before read completion"
    );
    ring.payload[write.first.start as usize].store(20, Ordering::Relaxed);
    ring.tail.store(write.next.sequence, Ordering::Release);
    true
}

fn read_twice(ring: &Ring) -> bool {
    let consumer = ConsumerCursor {
        sequence: u32::MAX - 1,
        slot: 0,
    };
    let first = consumer
        .plan_read(ring.tail.load(Ordering::Acquire), 1, 1)
        .unwrap();
    assert_eq!(
        ring.payload[first.first.start as usize].load(Ordering::Relaxed),
        10
    );
    ring.read_finished.store(true, Ordering::Relaxed);
    ring.head.store(first.next.sequence, Ordering::Release);

    let Some(second) = first
        .next
        .plan_read(ring.tail.load(Ordering::Acquire), 1, 1)
    else {
        return false;
    };
    assert_eq!(
        ring.payload[second.first.start as usize].load(Ordering::Relaxed),
        20,
        "publication before payload"
    );
    true
}

#[derive(Default)]
struct Outcomes {
    full: usize,
    published_unseen: usize,
    delivered: usize,
}

fn main() {
    let outcomes = HostArc::new(Mutex::new(Outcomes::default()));
    let mut model = Builder::new();
    model.max_threads = 2;
    model.max_branches = 256;
    model.preemption_bound = None;
    model.max_duration = None;
    model.max_permutations = None;
    model.checkpoint_file = None;
    model.expect_explicit_explore = false;
    model.check({
        let outcomes = HostArc::clone(&outcomes);
        move || {
            let ring = Arc::new(Ring {
                head: AtomicU32::new(u32::MAX - 1),
                tail: AtomicU32::new(u32::MAX),
                payload: [AtomicU32::new(10)],
                read_finished: AtomicBool::new(false),
            });
            let producer = thread::spawn({
                let ring = Arc::clone(&ring);
                move || try_refill(&ring)
            });
            let delivered = read_twice(&ring);
            let published = producer.join().unwrap();

            // Record outcomes only after join. This mutex cannot order the handoff.
            let mut outcomes = outcomes.lock().unwrap();
            match (published, delivered) {
                (false, false) => outcomes.full += 1,
                (true, false) => outcomes.published_unseen += 1,
                (true, true) => outcomes.delivered += 1,
                (false, true) => panic!("read a frame that was never published"),
            }
        }
    });
    let outcomes = outcomes.lock().unwrap();
    assert!(outcomes.full > 0 && outcomes.published_unseen > 0 && outcomes.delivered > 0);
    println!(
        "Handoff executions: {} still full, {} published but not observed, {} delivered",
        outcomes.full, outcomes.published_unseen, outcomes.delivered
    );
}

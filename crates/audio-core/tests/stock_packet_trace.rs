use audio_core::{
    SoloPlaybackClock,
    capture::{CaptureCompletion, CaptureResult, SoloCaptureLayout},
    packing::UrbPacking,
    playback_submission::SoloPlaybackStream,
    ring::ConsumerCursor,
    solo_playback_packet_bytes,
    spsc::FrameEnds,
};
use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicU32, AtomicU64},
};

const MICROFRAMES_PER_SECOND: u64 = 8_000;
const SAMPLE: u64 = MICROFRAMES_PER_SECOND; // one second of service intervals

#[derive(Default)]
struct Window {
    packets: u64,
    frames: u64,
    next_start: Option<u32>,
    last_completion: Option<u64>,
}

fn lengths(field: &str, count: usize) -> Vec<u32> {
    let bytes: Vec<_> = field.split(',').map(|s| s.parse().unwrap()).collect();
    assert_eq!(bytes.len(), count, "truncated descriptor vector");
    bytes
}

// Regroup one recorded eight-descriptor IN URB; only the lengths are from
// hardware. Give every synthetic frame a distinct value and poison the padding.
fn replay_capture(requested: &[u32], actual: &[u32]) {
    let width = u16::try_from(requested[0]).unwrap();
    assert!(requested.iter().all(|&bytes| bytes == u32::from(width)));
    assert_eq!(actual.len(), 8);
    for packing in [UrbPacking::One, UrbPacking::Two, UrbPacking::Four] {
        let n = usize::from(packing.microframes());
        let len = n * usize::from(width);
        let layout = SoloCaptureLayout::prepare(packing, width, 200, len).unwrap();
        let (mut h, mut t) = (AtomicU32::new(0), AtomicU32::new(0));
        let mut slots = [const { AtomicU64::new(0) }; 100];
        let mut fifo = FrameEnds::start(&mut h, &mut t, &mut slots, u32::MAX).unwrap();
        let mut sequence = 0u64;
        for group in actual.chunks_exact(n) {
            let mut transfer = vec![0xff; len];
            let mut expected = Vec::new();
            let mut replies = Vec::new();
            for (slot, &bytes) in transfer.chunks_exact_mut(usize::from(width)).zip(group) {
                let (frames, remainder) = slot[..bytes as usize].as_chunks_mut::<8>();
                assert_eq!(remainder, []);
                for frame in frames {
                    *frame = sequence.to_le_bytes();
                    expected.push(*frame);
                    sequence += 1;
                }
                replies.push(CaptureCompletion {
                    status: 0,
                    actual_length: bytes,
                });
            }
            assert_eq!(
                layout.publish(&replies, &transfer, &mut fifo.producer),
                Some(CaptureResult {
                    copied_bytes: expected.len() * 8,
                    dropped_packets: 0
                })
            );
            let mut delivered = vec![[0xff; 8]; expected.len()];
            assert!(fifo.consumer.try_read(&mut delivered));
            assert_eq!(delivered, expected);
        }
    }
}

fn replay(rate: u32, mode: &str, playback_phase: u64, capture_phase: u64) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/solo-0645-stock-iso")
        .join(format!("{rate}-{mode}.tsv"));
    let trace = fs::read_to_string(path).unwrap();
    let mut playback = Window::default();
    let mut capture = Window::default();
    let mut clock = SoloPlaybackClock::new(rate, 200).unwrap();
    for _ in 0..playback_phase {
        clock = clock.plan_packet().1;
    }
    let mut rows = trace.lines();
    assert_eq!(
        rows.next(),
        Some(
            "ep\tsubmit_us\tcomplete_us\tstart_frame\tinterval\tndesc\trequest_bytes\tactual_bytes"
        )
    );
    for row in rows {
        let fields: Vec<_> = row.split('\t').collect();
        let [ep, submit, complete, start, "1", ndesc, requested, actual] = fields[..] else {
            panic!("expected paired URBs with a one-microframe interval");
        };
        let (window, phase) = match ep {
            "01" => (&mut playback, playback_phase),
            "81" if mode == "duplex" => (&mut capture, capture_phase),
            _ => panic!("unexpected endpoint in {mode}"),
        };
        let submit: u64 = submit.parse().unwrap();
        let complete: u64 = complete.parse().unwrap();
        assert!(submit <= complete);
        assert!(window.last_completion.is_none_or(|t| t <= complete));
        window.last_completion = Some(complete);
        let start: u32 = start.parse().unwrap();
        let count: u32 = ndesc.parse().unwrap();
        assert!((1..=128).contains(&count));
        assert!(window.next_start.is_none_or(|s| s == start % 16384));
        window.next_start = Some((start + count) % 16384);
        assert!(window.packets < SAMPLE, "unexpected trailing URB");
        let requested = lengths(requested, count as usize);
        let actual = lengths(actual, count as usize);
        if ep == "81" {
            replay_capture(&requested, &actual);
        }
        for (request, received) in requested.into_iter().zip(actual) {
            assert!(received.is_multiple_of(8) && received <= request && request <= 200);
            let frames = received / 8;
            if ep == "01" {
                assert_eq!(request, received);
                let (planned, next) = clock.plan_packet();
                assert_eq!(planned * 8, request, "reproduce the stock OUT sequence");
                clock = next;
                assert_eq!(
                    solo_playback_packet_bytes(rate, frames, 200),
                    Some(received),
                    "production admission rejected stock playback"
                );
            }
            if window.packets < SAMPLE {
                window.packets += 1;
                window.frames += u64::from(frames);
                let through = |n| n * u64::from(rate) / MICROFRAMES_PER_SECOND;
                assert_eq!(
                    window.frames,
                    through(phase + window.packets) - through(phase),
                    "{rate} Hz, {mode}, endpoint {ep}, prefix {}",
                    window.packets
                );
            }
        }
    }
    assert_eq!((playback.packets, playback.frames), (SAMPLE, rate.into()));
    if mode == "duplex" {
        assert_eq!((capture.packets, capture.frames), (SAMPLE, rate.into()));
    }
}

#[test]
fn stock_windows_match_the_observed_phase_and_playback_admission() {
    // At 44.1 kHz these are the fitted offsets modulo 80 for the saved
    // windows. An integral rate has no observable fractional phase.
    for (rate, mode, playback, capture) in [
        (44_100, "playback", 61, 0),
        (44_100, "duplex", 4, 55),
        (48_000, "playback", 0, 0),
        (48_000, "duplex", 0, 0),
        (96_000, "playback", 0, 0),
        (96_000, "duplex", 0, 0),
    ] {
        replay(rate, mode, playback, capture);
    }
}

#[test]
fn regrouped_submissions_preserve_the_fractional_stock_out_windows() {
    // Stock URBs group differently. Flatten their OUT descriptors and replay
    // the same service order at each permitted candidate grouping.
    let fifo: [[u8; 8]; 97] = core::array::from_fn(|i| [u8::try_from(i).unwrap(); 8]);
    for (mode, phase) in [("playback", 61), ("duplex", 4)] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "tests/fixtures/solo-0645-stock-iso/44100-{mode}.tsv"
        ));
        let trace = fs::read_to_string(path).unwrap();
        let out: Vec<u32> = trace
            .lines()
            .filter(|row| row.starts_with("01\t"))
            .flat_map(|row| {
                let columns: Vec<_> = row.split('\t').collect();
                lengths(columns[6], columns[5].parse().unwrap())
            })
            .take(8_000)
            .collect();
        assert_eq!(out.len(), 8_000);
        let mut clock = SoloPlaybackClock::new(44_100, 200).unwrap();
        for _ in 0..phase {
            clock = clock.plan_packet().1;
        }
        for packing in [UrbPacking::One, UrbPacking::Two, UrbPacking::Four] {
            let mut head = ConsumerCursor {
                sequence: u32::MAX - 5,
                slot: 94,
            };
            let mut stream = SoloPlaybackStream::new(clock, head, packing);
            let mut transfer = [[0; 8]; 24];
            for packets in out.chunks_exact(usize::from(packing.microframes())) {
                let frames = packets.iter().sum::<u32>() / 8;
                let tail = head.sequence.wrapping_add(97);
                let next = stream
                    .submit(tail, &fifo, &mut transfer, |lengths, data| {
                        assert_eq!(lengths, packets);
                        assert_eq!(data.len(), frames as usize);
                        for (i, frame) in data.iter().enumerate() {
                            assert_eq!(frame, &fifo[(head.slot as usize + i) % fifo.len()]);
                        }
                        Ok::<(), ()>(())
                    })
                    .unwrap();
                head.sequence = head.sequence.wrapping_add(frames);
                head.slot = (head.slot + frames) % 97;
                assert_eq!(next, head);
            }
        }
    }
}

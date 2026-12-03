use audio_core::{
    capture::{CaptureCompletion, CaptureResult, SoloCaptureLayout},
    lifecycle::Event,
    packing::UrbPacking,
    requests::StreamIdentity,
    spsc::FrameEnds,
};
use std::sync::atomic::{AtomicU32, AtomicU64};

const EMPTY: CaptureCompletion = CaptureCompletion {
    actual_length: 0,
    status: 0,
};
const FRAME: CaptureCompletion = CaptureCompletion {
    actual_length: 8,
    status: 0,
};

#[test]
fn prepare_checks_the_entire_reservation_before_submit() {
    for packing in [UrbPacking::One, UrbPacking::Two, UrbPacking::Four] {
        let n = usize::from(packing.microframes());
        for invalid in [65_544, u32::MAX] {
            assert!(SoloCaptureLayout::prepare(packing, invalid, u16::MAX, usize::MAX).is_none());
        }
        for width in [1, 23, 72, 200, u16::MAX] {
            let end = n * usize::from(width);
            let request = u32::from(width);
            assert!(SoloCaptureLayout::prepare(packing, 0, width, end).is_none());
            assert!(SoloCaptureLayout::prepare(packing, request, width - 1, end).is_none());
            assert!(SoloCaptureLayout::prepare(packing, request, width, end - 1).is_none());
            let layout = SoloCaptureLayout::prepare(packing, request, width, end + 1).unwrap();
            assert_eq!(layout.transfer_bytes(), end);
            let ranges: Vec<_> = (0..end)
                .step_by(usize::from(width))
                .map(|start| start..start + usize::from(width))
                .collect();
            assert_eq!(layout.slots().collect::<Vec<_>>(), ranges);
        }
    }
}

#[test]
fn invalid_batch_writes_nothing_and_a_full_fifo_accepts_an_empty_completion() {
    let layout = SoloCaptureLayout::prepare(UrbPacking::Four, 17, 200, 80).unwrap();
    let (mut head, mut tail) = (AtomicU32::new(0), AtomicU32::new(0));
    let mut cells = [AtomicU64::new(0)];
    let mut ends = FrameEnds::start(&mut head, &mut tail, &mut cells, 0).unwrap();
    let data: [u8; 80] = core::array::from_fn(|i| u8::try_from(i).unwrap());
    for (count, len) in [(0, 68), (3, 80), (5, 68), (4, 67)] {
        assert_eq!(
            layout.publish(&[FRAME; 5][..count], &data[..len], &mut ends.producer),
            None
        );
        assert!(!ends.consumer.try_read(&mut [[0; 8]]));
    }
    let replies = [
        CaptureCompletion {
            actual_length: 16,
            ..FRAME
        },
        FRAME,
        FRAME,
        EMPTY,
    ];
    assert_eq!(
        layout.publish(&replies, &data, &mut ends.producer),
        Some(CaptureResult {
            copied_bytes: 8,
            dropped_packets: 2
        }),
    );
    let mut read = [[0; 8]];
    assert!(ends.consumer.try_read(&mut read));
    assert_eq!(read[0], data[17..25]);
}

#[test]
fn deferred_giveback_publishes_packed_frames_only_while_running() {
    for close in [false, true] {
        let mut identity = StreamIdentity::default();
        let mut owner = identity.requests::<1>();
        for event in [
            Event::Probe,
            Event::ProbeReady,
            Event::Prepare,
            Event::Start,
        ] {
            assert!(owner.apply(event));
        }
        let layout = SoloCaptureLayout::prepare(UrbPacking::Two, 8, 200, 16).unwrap();
        let id = owner.reserve(0).unwrap();
        let token = owner.defer(id).unwrap();
        if close {
            assert!(owner.apply(Event::Stop));
        }
        let (mut head, mut tail) = (AtomicU32::new(0), AtomicU32::new(0));
        let mut cells = [const { AtomicU64::new(0) }; 2];
        let mut ends = FrameEnds::start(&mut head, &mut tail, &mut cells, 0).unwrap();
        let result = owner
            .finish_deferred(token, |_| {
                layout
                    .publish(&[FRAME; 2], &[0x31; 16], &mut ends.producer)
                    .unwrap()
            })
            .unwrap_or_else(|_| panic!("matching deferred capture owner rejected the token"));
        assert_eq!(
            result,
            (!close).then_some(CaptureResult {
                copied_bytes: 16,
                dropped_packets: 0
            })
        );
        let mut frames = [[0; 8]; 2];
        if close {
            assert!(!ends.consumer.try_read(&mut frames[..1]));
        } else {
            assert!(ends.consumer.try_read(&mut frames));
            assert_eq!(frames, [[0x31; 8]; 2]);
        }
        assert_eq!(owner.lifecycle().inflight(), 0);
    }
}

use audio_core::{
    capture::{CaptureCompletion, CaptureResult, SoloCaptureLayout},
    packing::UrbPacking,
    spsc::FrameEnds,
};
use std::sync::atomic::{AtomicU32, AtomicU64};

fn completion(actual_length: u32, status: i32) -> CaptureCompletion {
    CaptureCompletion {
        actual_length,
        status,
    }
}

#[test]
fn short_and_failed_packets_do_not_shift_the_next_capture_slot() {
    let layout = SoloCaptureLayout::prepare(UrbPacking::Four, 24, 32, 96).unwrap();
    let transfer: [u8; 96] = core::array::from_fn(|i| u8::try_from(i).unwrap());
    let (mut head, mut tail) = (AtomicU32::new(0), AtomicU32::new(0));
    let mut cells = [const { AtomicU64::new(0) }; 3];
    let mut ends = FrameEnds::start(&mut head, &mut tail, &mut cells, u32::MAX).unwrap();
    let packets = [
        completion(8, 0),   // short
        completion(24, -1), // status failure
        completion(32, 0),  // would cross its slot
        completion(16, 0),
    ];
    assert_eq!(
        layout.publish(&packets, &transfer, &mut ends.producer),
        Some(CaptureResult {
            copied_bytes: 24,
            dropped_packets: 2,
        }),
        "publish the actual prefixes of the saved capture reservations"
    );
    let mut frames = [[0; 8]; 3];
    assert!(ends.consumer.try_read(&mut frames));
    assert_eq!(frames[0], transfer[..8]);
    assert_eq!(frames[1], transfer[72..80]);
    assert_eq!(frames[2], transfer[80..88]);
}

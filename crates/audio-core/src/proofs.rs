use super::{SoloEndpoint, packet_range, parse_solo_endpoint};

#[kani::proof]
#[kani::unwind(257)]
fn endpoint_prefix_matches_descriptor_fields() {
    let bytes: [u8; 256] = kani::any();
    let length: usize = kani::any();
    kani::assume(length <= bytes.len());
    let result = parse_solo_endpoint(&bytes[..length]);

    let valid_header = length >= 7
        && bytes[0] == 7
        && bytes[1] == 5
        && bytes[3] == 13
        && u16::from_le_bytes([bytes[4], bytes[5]]) == 200
        && bytes[6] == 1;
    assert_eq!(
        result == Some(SoloEndpoint::Playback),
        valid_header && bytes[2] == 1
    );
    assert_eq!(
        result == Some(SoloEndpoint::Capture),
        valid_header && bytes[2] == 129
    );
    kani::cover!(result == Some(SoloEndpoint::Playback));
    kani::cover!(result == Some(SoloEndpoint::Capture));
    kani::cover!(length < 7 && result.is_none());
}

#[kani::proof]
#[kani::unwind(2)]
fn packet_range_is_exact_and_in_bounds() {
    let offset: usize = kani::any();
    let length: u32 = kani::any();
    let stride: u32 = kani::any();
    let limit: u16 = kani::any();
    let capacity: usize = kani::any();
    let result = packet_range(offset, length, stride, limit, capacity);

    // The oracle computes the mathematical end without host-width wrap.
    let end = offset as u128 + u128::from(length);
    let valid = stride != 0
        && length.is_multiple_of(stride)
        && length <= u32::from(limit)
        && end <= capacity as u128;
    assert_eq!(result.is_some(), valid);
    if let Some(range) = result {
        assert_eq!(range.start, offset);
        assert_eq!(range.end as u128, end);
        assert!(range.start <= range.end && range.end <= capacity);
        kani::cover!(length > 0 && range.end == capacity);
        kani::cover!(length == 0 && offset == capacity);
    }
    kani::cover!(end > usize::MAX as u128 && length <= u32::from(limit));
}

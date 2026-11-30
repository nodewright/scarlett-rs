use super::{
    SoloEndpoint, capture_packet_range, matches_solo_device, packet_range, parse_solo_endpoint,
};

#[kani::proof]
fn solo_match_requires_both_ids_and_high_speed() {
    let vendor: u16 = kani::any();
    let product: u16 = kani::any();
    let high_speed: bool = kani::any();
    let matched = matches_solo_device(vendor, product, high_speed);
    let id = (u32::from(vendor) << 16) | u32::from(product);
    kani::assert(
        matched == (id == 0x1235_8211 && high_speed),
        "only the high-speed Solo ID pair matches",
    );
    kani::cover!(matched);
    kani::cover!(id == 0x1235_8211 && !matched);
}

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
    kani::assert(
        (result == Some(SoloEndpoint::Playback)) == (valid_header && bytes[2] == 1),
        "playback matches exactly the stock OUT descriptor",
    );
    kani::assert(
        (result == Some(SoloEndpoint::Capture)) == (valid_header && bytes[2] == 129),
        "capture matches exactly the stock IN descriptor",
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
    kani::assert(
        result.is_some() == valid,
        "packet acceptance matches byte geometry",
    );
    if let Some(range) = result {
        kani::assert(range.start == offset, "exact packet start");
        kani::assert(range.end as u128 == end, "exact packet end without wrap");
        kani::assert(
            range.start <= range.end && range.end <= capacity,
            "range fits the DMA buffer",
        );
        kani::cover!(length > 0 && range.end == capacity);
        kani::cover!(length == 0 && offset == capacity);
    }
    kani::cover!(end > usize::MAX as u128 && length <= u32::from(limit));
}

#[kani::proof]
#[kani::unwind(2)]
fn capture_range_respects_dma_and_ring_grant() {
    let offset: usize = kani::any();
    let length: u32 = kani::any();
    let stride: u32 = kani::any();
    let limit: u16 = kani::any();
    let dma_capacity: usize = kani::any();
    let writable: usize = kani::any();
    let packet = capture_packet_range(offset, length, stride, limit, dma_capacity, writable);
    let end = offset as u128 + u128::from(length);
    let valid_geometry = length <= u32::from(limit)
        && stride != 0
        && length.is_multiple_of(stride)
        && end <= dma_capacity as u128;
    kani::assert(
        packet.is_some() == (valid_geometry && u128::from(length) <= writable as u128),
        "whole packet fits both DMA and writable ring grant",
    );
    if let Some(range) = packet {
        kani::assert(
            range.start == offset && range.end as u128 == end,
            "capture returns the exact DMA source range",
        );
        kani::cover!(length > 0 && range.len() == writable && range.end == dma_capacity);
    }
    kani::cover!(valid_geometry && writable as u128 + 1 == u128::from(length));
}

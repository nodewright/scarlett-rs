use audio_core::solo_control::ClockRangeRead;

#[test]
fn range_read_probes_the_subrange_count_on_the_resolved_source() {
    let read = ClockRangeRead {
        control_interface: 0,
        clock_source: 0x29,
    };
    assert_eq!(
        read.count_request(),
        Some([0xa1, 2, 0, 1, 0, 0x29, 2, 0]),
        "request the two-byte frequency RANGE count"
    );
    assert_eq!(
        ClockRangeRead {
            clock_source: 0,
            ..read
        }
        .count_request(),
        None
    );
}

#[test]
fn range_read_sizes_the_second_transfer_from_a_complete_count() {
    let read = ClockRangeRead {
        control_interface: 3,
        clock_source: 0x52,
    };
    for (wire_count, length) in [
        ([1, 0], [14, 0]),
        ([6, 0], [74, 0]),
        ([0, 1], [2, 12]),
        ([0x55, 0x15], [0xfe, 0xff]),
    ] {
        assert_eq!(
            read.table_request(&wire_count),
            Some([0xa1, 2, 0, 1, 3, 0x52, length[0], length[1]]),
            "request exactly the count prefix and all twelve-byte subranges"
        );
    }
    for unusable in [
        &[][..],
        &[1],
        &[1, 0, 0],
        &[0, 0],
        &[0x56, 0x15],
        &[255, 255],
    ] {
        assert_eq!(read.table_request(unusable), None);
    }
    assert_eq!(
        ClockRangeRead {
            clock_source: 0,
            ..read
        }
        .table_request(&[1, 0]),
        None
    );
}

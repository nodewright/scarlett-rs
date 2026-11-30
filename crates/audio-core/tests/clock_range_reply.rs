use audio_core::solo_control::solo_clock_range_supports;

fn table(rows: &[[u32; 3]]) -> Vec<u8> {
    let mut bytes = u16::try_from(rows.len()).unwrap().to_le_bytes().to_vec();
    for row in rows {
        for value in row {
            bytes.extend(value.to_le_bytes());
        }
    }
    bytes
}

#[test]
fn only_report_solo_rates_on_the_grid_of_a_complete_range() {
    let reply = table(&[[44_100, 44_100, 0], [48_000, 192_000, 48_000]]);
    for (hz, expected) in [
        (44_100, true),
        (48_000, true),
        (88_200, false),
        (96_000, true),
        (176_400, false),
        (192_000, true),
        (144_000, false),
    ] {
        assert_eq!(
            solo_clock_range_supports(2, &reply, hz),
            Some(expected),
            "report exactly the Solo rates advertised by the complete table"
        );
    }
    let all = table(&[[0, u32::MAX, 1]]);
    for hz in [44_100, 48_000, 88_200, 96_000, 176_400, 192_000] {
        assert_eq!(solo_clock_range_supports(1, &all, hz), Some(true));
    }
    assert_eq!(solo_clock_range_supports(1, &all, 0), Some(false));
}

#[test]
fn malformed_later_rows_invalidate_an_earlier_match() {
    for later in [
        [44_100, 48_000, 1],
        [32_000, 32_000, 0],
        [96_000, 48_000, 1],
        [48_000, 48_000, 1],
        [48_000, 96_000, 0],
        [48_000, 96_000, 47_999],
    ] {
        let reply = table(&[[44_100, 44_100, 0], later]);
        for hz in [44_100, 96_000, 123] {
            assert_eq!(
                solo_clock_range_supports(2, &reply, hz),
                None,
                "a malformed table is unknown even after a match: {later:?}"
            );
        }
    }
}

#[test]
fn the_probe_echo_and_usb_transfer_length_must_agree() {
    let mut bytes = table(&[[48_000, 48_000, 0]]);
    for end in 0..bytes.len() {
        assert_eq!(solo_clock_range_supports(1, &bytes[..end], 48_000), None);
    }
    assert_eq!(solo_clock_range_supports(0, &[0, 0], 48_000), None);
    assert_eq!(solo_clock_range_supports(2, &bytes, 48_000), None);
    bytes[1] = 1;
    assert_eq!(solo_clock_range_supports(1, &bytes, 48_000), None);
    bytes[1] = 0;
    bytes.push(0);
    assert_eq!(solo_clock_range_supports(1, &bytes, 48_000), None);
    let rows: Vec<_> = (0..5462).map(|i| [44_100 + i, 44_100 + i, 0]).collect();
    assert_eq!(
        solo_clock_range_supports(5461, &table(&rows[..5461]), 48_000),
        Some(true)
    );
    assert_eq!(solo_clock_range_supports(5462, &table(&rows), 48_000), None);
}

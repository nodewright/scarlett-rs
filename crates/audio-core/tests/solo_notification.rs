use audio_core::solo_control::{NotificationMode, SoloNotification};

#[test]
fn deliver_only_the_gen3a_flags_enabled_in_this_mode() {
    // ACK, input-other, direct-monitor, and unrelated bits in both dwords.
    let packet = [0x09, 0x44, 0x80, 0x81, 0xde, 0xad, 0xbe, 0xef];
    let ready = NotificationMode::ControlsReady;
    assert_eq!(
        ready.decode(0, &packet),
        Some(SoloNotification {
            command_ack: true,
            input_controls_changed: true,
            direct_monitor_changed: true,
        }),
        "deliver the three Gen 3a flags together after control initialization"
    );
    assert_eq!(
        NotificationMode::AckOnly.decode(0, &packet),
        Some(SoloNotification {
            command_ack: true,
            ..SoloNotification::default()
        })
    );
    assert_eq!(NotificationMode::Disabled.decode(0, &packet), None);
    for (bytes, expected) in [
        (
            [0, 0, 0x80, 0],
            SoloNotification {
                input_controls_changed: true,
                ..SoloNotification::default()
            },
        ),
        (
            [0, 0, 0, 1],
            SoloNotification {
                direct_monitor_changed: true,
                ..SoloNotification::default()
            },
        ),
        ([8, 0xff, 0x7f, 0xfe], SoloNotification::default()),
    ] {
        let mut packet = [0xff; 8];
        packet[..4].copy_from_slice(&bytes);
        assert_eq!(ready.decode(0, &packet), Some(expected));
        assert_eq!(
            NotificationMode::AckOnly.decode(0, &packet),
            Some(SoloNotification::default())
        );
    }
}

#[test]
fn an_error_or_partial_transfer_never_acknowledges_a_command() {
    let buffer = [0xff; 64]; // Endpoint capacity is not actual_length.
    for mode in [NotificationMode::AckOnly, NotificationMode::ControlsReady] {
        for length in (0..=64).filter(|&n| n != 8) {
            assert_eq!(mode.decode(0, &buffer[..length]), None);
        }
        for status in [-2, -71, -104, -108, 1] {
            assert_eq!(mode.decode(status, &buffer[..8]), None);
        }
        assert_eq!(mode.decode(0, &[0; 8]), Some(SoloNotification::default()));
    }
}

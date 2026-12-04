use super::{
    SoloEndpoint, SoloStreamClock, configuration_body, solo_configuration_clock,
    solo_vendor_interface, split_descriptor,
};
use crate::matches_solo_device;

/// Descriptor targets for a Solo probe, before interface claims or USB I/O.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SoloProbeConfiguration {
    /// Clock linked to the playback terminal.
    pub playback_clock: SoloStreamClock,
    /// Clock linked to the capture terminal, possibly different from playback.
    pub capture_clock: SoloStreamClock,
    /// Vendor interface whose default altsetting owns the notification endpoint.
    pub vendor_interface: u8,
}

/// Resolve the descriptor targets for one high-speed Solo's `AudioControl`
/// probe. Supply host-endian IDs, the callback's (interface number, alternate
/// setting), and the complete current configuration from the same attachment.
/// Both streaming interfaces must have an endpoint-free UAC2 default setting,
/// a compatible streaming setting and a readable clock linked to its terminal.
/// A result describes available settings; it does not select an alternate,
/// start polling, establish a rate or advertise a capability.
#[must_use]
pub fn solo_probe_configuration(
    usb_ids: (u16, u16),
    high_speed: bool,
    callback: (u8, u8),
    configuration: &[u8],
) -> Option<SoloProbeConfiguration> {
    if !matches_solo_device(usb_ids.0, usb_ids.1, high_speed) || callback != (0, 0) {
        return None;
    }
    // The vendor lookup requires exactly one default per interface. The
    // clock lookups require both streaming interfaces in the Solo function.
    // Additionally check the contents of their default settings.
    check_idle_settings(configuration)?;
    Some(SoloProbeConfiguration {
        playback_clock: solo_configuration_clock(configuration, SoloEndpoint::Playback)?,
        capture_clock: solo_configuration_clock(configuration, SoloEndpoint::Capture)?,
        vendor_interface: solo_vendor_interface(configuration)?,
    })
}

fn check_idle_settings(configuration: &[u8]) -> Option<()> {
    let mut remaining = configuration_body(configuration).ok()?;
    let mut in_idle = false;
    while !remaining.is_empty() {
        let (descriptor, tail) = split_descriptor(remaining).ok()?;
        remaining = tail;
        match descriptor {
            [9, 4, 1 | 2, 0, 0, 1, 2, 0x20, _] => in_idle = true,
            [9, 4, 1 | 2, 0, ..] => return None,
            [_, 4 | 11, ..] => in_idle = false,
            [_, 5, ..] if in_idle => return None,
            _ => {}
        }
    }
    Some(())
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(26)] // 25 descriptors after the configuration header
    fn probe_targets_require_identity_both_defaults_and_both_clocks() {
        let stock = include_bytes!("../../tests/fixtures/solo-0645-config.bin");
        let mut bytes = *stock;
        // Move the opaque eight-byte descriptor after playback alt 0 and
        // vary its type while keeping the resulting descriptor lengths fixed.
        bytes[154..162].copy_from_slice(&stock[192..200]);
        bytes[162..200].copy_from_slice(&stock[154..192]);
        let endpoint: bool = kani::any();
        bytes[155] = if endpoint { 5 } else { 0x25 };
        let capture: bool = kani::any();
        let declaration: [u8; 4] = kani::any();
        if capture {
            bytes[204..208].copy_from_slice(&declaration);
        } else {
            bytes[149..153].copy_from_slice(&declaration);
        }
        bytes[174] = kani::any(); // playback terminal link
        bytes[221] = kani::any(); // capture terminal link
        bytes[266] = kani::any(); // vendor endpoint address
        let ids = kani::any();
        let high = kani::any();
        let callback = kani::any();
        let actual = solo_probe_configuration(ids, high, callback, &bytes);
        let valid_targets = ids == (0x1235, 0x8211)
            && high
            && callback == (0, 0)
            && declaration == [0, 1, 2, 32]
            && bytes[174] == 2
            && bytes[221] == 22
            && bytes[266] == 131;
        let clock = SoloStreamClock {
            control_interface: 0,
            source_id: 0x29,
            source_controls: 7,
        };
        kani::assert(
            actual
                == (valid_targets && !endpoint).then_some(SoloProbeConfiguration {
                    playback_clock: clock,
                    capture_clock: clock,
                    vendor_interface: 3,
                }),
            "only a matched callback with two idle settings and all targets is admitted",
        );
        kani::cover!(actual.is_some() && capture);
        kani::cover!(actual.is_some() && !capture);
        kani::cover!(valid_targets && endpoint && actual.is_none());
    }
}

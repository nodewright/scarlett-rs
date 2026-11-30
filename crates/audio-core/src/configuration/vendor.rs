use super::{configuration_body, split_descriptor};

/// Resolve the interface number for Solo vendor EP0 requests from one complete
/// configuration of an already matched high-speed Solo. Require one default
/// vendor interface outside the Solo audio interfaces (0–2) and its observed
/// interrupt IN descriptor. Scan the rest of the configuration before returning
/// a target. This identifies a descriptor, not a claimed or active interface.
#[must_use]
pub fn solo_vendor_interface(configuration: &[u8]) -> Option<u8> {
    let mut remaining = configuration_body(configuration).ok()?;
    let interface_count = configuration[4];
    let mut scan = VendorScan {
        missing_defaults: interface_count,
        ..VendorScan::default()
    };
    while !remaining.is_empty() {
        let (descriptor, tail) = split_descriptor(remaining).ok()?;
        scan.record(descriptor, interface_count)?;
        remaining = tail;
    }
    if scan.endpoint_found && scan.missing_defaults == 0 {
        scan.number
    } else {
        None
    }
}

#[derive(Clone, Copy, Default)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct VendorScan {
    // One bit per possible interface number, across all classes. A second
    // alt 0 with the same number would make the EP0 wIndex ambiguous.
    seen_defaults: [u8; 32],
    missing_defaults: u8,
    number: Option<u8>,
    in_vendor: bool,
    endpoint_found: bool,
}

impl VendorScan {
    fn record(&mut self, descriptor: &[u8], interface_count: u8) -> Option<()> {
        match descriptor {
            [9, 4, number, alt, count, class, subclass, protocol, _] => {
                if *number >= interface_count {
                    return None;
                }
                if *alt == 0 {
                    let group = &mut self.seen_defaults[usize::from(number / 8)];
                    let bit = 1 << (number % 8);
                    if *group & bit != 0 {
                        return None;
                    }
                    *group |= bit;
                    self.missing_defaults = self.missing_defaults.checked_sub(1)?;
                }
                self.in_vendor = *alt == 0 && *class == 0xff;
                if self.in_vendor {
                    if self.number.is_some()
                        || *number < 3
                        || (*count, *subclass, *protocol) != (1, 1, 0x20)
                    {
                        return None;
                    }
                    self.number = Some(*number);
                }
            }
            [8, 11, ..] => self.in_vendor = false, // new interface association
            [_, 2 | 4 | 11, ..] => return None, // nested configuration or malformed interface/IAD
            [_, 5, ..] if descriptor.len() < 7 => return None,
            [_, 5, ..] if self.in_vendor => {
                if self.endpoint_found || descriptor != [7, 5, 0x83, 3, 64, 0, 1] {
                    return None;
                }
                self.endpoint_found = true;
            }
            _ => {}
        }
        Some(())
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(8)] // seven endpoint bytes
    fn vendor_descriptor_changes_only_its_own_scope() {
        let input = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let Ok((descriptor, _)) = split_descriptor(input) else {
            return;
        };
        let before: VendorScan = kani::any();
        let mut after = before;
        let count: u8 = kani::any();
        if after.record(descriptor, count).is_none() {
            return;
        }

        let interface = descriptor[1] == 4;
        let default = interface && descriptor[3] == 0;
        let candidate = default && descriptor[5] == 255;
        let endpoint = descriptor[1] == 5 && before.in_vendor;
        if interface {
            kani::assert(
                descriptor.len() == 9 && descriptor[2] < count,
                "interface is complete and in range",
            );
        }
        if candidate {
            kani::assert(
                before.number.is_none()
                    && descriptor[2] >= 3
                    && descriptor[4] == 1
                    && descriptor[6] == 1
                    && descriptor[7] == 32,
                "unique Solo vendor declaration",
            );
        }
        let expected_scope = if interface {
            candidate
        } else {
            descriptor[1] != 11 && before.in_vendor
        };
        kani::assert(
            after.in_vendor == expected_scope,
            "interface and association boundaries replace scope",
        );
        kani::assert(
            after.number
                == if candidate {
                    Some(descriptor[2])
                } else {
                    before.number
                },
            "only a vendor declaration supplies a target number",
        );
        if endpoint {
            kani::assert(
                !before.endpoint_found && descriptor == [7, 5, 131, 3, 64, 0, 1],
                "only one complete Solo interrupt IN endpoint qualifies",
            );
        }
        kani::assert(
            after.endpoint_found == (before.endpoint_found || endpoint),
            "a foreign endpoint cannot qualify the target",
        );

        let probe: u8 = kani::any();
        let group = usize::from(probe / 8);
        let bit = 1 << (probe % 8);
        let was_seen = before.seen_defaults[group] & bit != 0;
        let newly_seen = default && probe == descriptor[2];
        kani::assert(
            !(was_seen && newly_seen)
                && (after.seen_defaults[group] & bit != 0) == (was_seen || newly_seen),
            "each default claims exactly its own unused interface number",
        );
        kani::assert(
            u16::from(after.missing_defaults) + u16::from(default)
                == u16::from(before.missing_defaults),
            "only a default consumes a slot",
        );
        kani::cover!(candidate && newly_seen && probe == 254);
        kani::cover!(endpoint);
        kani::cover!(before.in_vendor && !after.in_vendor && descriptor[1] == 11);
    }

    #[kani::proof]
    #[kani::unwind(26)] // 25 descriptors after the configuration header
    fn complete_solo_vendor_lookup_requires_its_interface_and_endpoint() {
        let mut bytes = *include_bytes!("../../tests/fixtures/solo-0645-config.bin");
        bytes[4] = kani::any();
        // Keep descriptor boundaries fixed; vary both interface and endpoint fields.
        bytes[257..264].copy_from_slice(&kani::any::<[u8; 7]>());
        bytes[266..271].copy_from_slice(&kani::any::<[u8; 5]>());
        let actual = solo_vendor_interface(&bytes);
        let valid = bytes[4] == 4
            && bytes[257..263] == [3, 0, 1, 255, 1, 32]
            && bytes[266..271] == [131, 3, 64, 0, 1];
        kani::assert(
            actual == valid.then_some(3),
            "exact vendor EP0 target in the cached configuration",
        );
        kani::cover!(actual == Some(3) && bytes[263] == 255);
        kani::cover!(actual.is_none() && bytes[257] == 2 && bytes[258] == 0);
    }

    #[kani::proof]
    #[kani::unwind(8)] // five interfaces and one endpoint; compare seven endpoint bytes
    fn ep0_number_comes_from_the_unique_default_that_owns_the_endpoint() {
        let vendor: u8 = kani::any();
        let other: u8 = kani::any();
        let crossed: bool = kani::any();
        let foreign = [9, 4, other, 0, 0, 0xfe, 0, 0, 0];
        let endpoint = [7, 5, 0x83, 3, 64, 0, 1];
        let mut bytes = [
            9, 2, 61, 0, 5, 1, 0, 128, 50, // configuration
            9, 4, 0, 0, 0, 1, 1, 32, 0, // audio control
            9, 4, 1, 0, 0, 1, 2, 32, 0, // playback alt 0
            9, 4, 2, 0, 0, 1, 2, 32, 0, // capture alt 0
            9, 4, vendor, 0, 1, 255, 1, 32, 0, // candidate
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // last two descriptors
        ];
        if crossed {
            bytes[45..54].copy_from_slice(&foreign);
            bytes[54..].copy_from_slice(&endpoint);
        } else {
            bytes[45..52].copy_from_slice(&endpoint);
            bytes[52..].copy_from_slice(&foreign);
        }
        let actual = solo_vendor_interface(&bytes);
        let unique = matches!((vendor, other), (3, 4) | (4, 3));
        kani::assert(
            actual == (unique && !crossed).then_some(vendor),
            "return the declared EP0 number only when its own default owns the endpoint",
        );
        kani::cover!(actual == Some(4));
        kani::cover!(unique && crossed && actual.is_none());
        kani::cover!(vendor == 4 && other == 4 && !crossed && actual.is_none());
    }
}

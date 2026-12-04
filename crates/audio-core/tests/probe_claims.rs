use audio_core::probe_claims::{ProbeInterfaces, claim_solo_probe_interfaces};

const SOLO: &[u8; 271] = include_bytes!("fixtures/solo-0645-config.bin");
const IDS: (u16, u16) = (0x1235, 0x8211);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Owner {
    Foreign,
    Ours(u32),
}

#[derive(Debug, Eq, PartialEq)]
struct Receipt(u8, u32);

#[derive(Debug, Eq, PartialEq)]
enum Call {
    Claim(u8),
    Release(u8, u32),
}

struct Bus {
    owners: [Option<Owner>; 5],
    calls: Vec<Call>,
    next: u32,
}

impl Bus {
    fn new() -> Self {
        Self {
            owners: [None; 5],
            calls: Vec::new(),
            next: 101,
        }
    }
}

impl ProbeInterfaces for Bus {
    type Claim = Receipt;
    type Error = (u8, i32);

    fn claim(&mut self, number: u8) -> Result<Receipt, Self::Error> {
        self.calls.push(Call::Claim(number));
        let owner = &mut self.owners[usize::from(number)];
        if owner.is_some() {
            return Err((number, -16));
        }
        let id = self.next;
        self.next += 1;
        *owner = Some(Owner::Ours(id));
        Ok(Receipt(number, id))
    }

    fn release(&mut self, Receipt(number, id): Receipt) {
        let owner = &mut self.owners[usize::from(number)];
        assert_eq!(*owner, Some(Owner::Ours(id)));
        *owner = None;
        self.calls.push(Call::Release(number, id));
    }
}

#[test]
fn each_refusal_restores_earlier_claims_without_touching_a_foreign_owner() {
    for (busy, expected) in [
        (1, vec![Call::Claim(1)]),
        (
            2,
            vec![Call::Claim(1), Call::Claim(2), Call::Release(1, 101)],
        ),
        (
            3,
            vec![
                Call::Claim(1),
                Call::Claim(2),
                Call::Claim(3),
                Call::Release(2, 102),
                Call::Release(1, 101),
            ],
        ),
    ] {
        let mut bus = Bus::new();
        bus.owners[0] = Some(Owner::Ours(100)); // AudioControl callback
        bus.owners[usize::from(busy)] = Some(Owner::Foreign);
        let before = bus.owners;
        let error = claim_solo_probe_interfaces(IDS, true, (0, 0), SOLO, &mut bus).unwrap_err();
        assert_eq!(error, (busy, -16));
        assert_eq!(
            bus.calls, expected,
            "rollback must release exactly the accepted receipts in reverse order"
        );
        assert_eq!(bus.owners, before);
    }
}

#[test]
fn hand_off_both_streams_and_the_discovered_vendor_only_on_complete_success() {
    let mut moved = SOLO.to_vec();
    moved[257] = 4;
    moved[4] = 5;
    moved.splice(255..255, [9, 4, 3, 0, 0, 0xfe, 0, 0, 0]);
    let length = u16::try_from(moved.len()).unwrap().to_le_bytes();
    moved[2..4].copy_from_slice(&length);
    let mut bus = Bus::new();
    bus.owners[3] = Some(Owner::Foreign);
    let claims = claim_solo_probe_interfaces(IDS, true, (0, 0), &moved, &mut bus)
        .unwrap()
        .unwrap();
    assert_eq!(claims.configuration.vendor_interface, 4);
    assert_eq!(claims.configuration.playback_clock.source_id, 0x29);
    assert_eq!(claims.configuration.capture_clock.source_id, 0x29);
    assert_eq!(claims.playback, Receipt(1, 101));
    assert_eq!(claims.capture, Receipt(2, 102));
    assert_eq!(claims.vendor, Receipt(4, 103));
    assert_eq!(bus.calls, [Call::Claim(1), Call::Claim(2), Call::Claim(4)]);
    bus.release(claims.vendor);
    bus.release(claims.capture);
    bus.release(claims.playback);
    assert_eq!(bus.owners, [None, None, None, Some(Owner::Foreign), None]);
}

#[test]
fn a_wrong_callback_or_incomplete_configuration_does_not_attempt_a_claim() {
    let mut truncated = SOLO.to_vec();
    truncated.pop();
    let mut bus = Bus::new();
    for (ids, high, callback, bytes) in [
        ((IDS.0, 0x8210), true, (0, 0), SOLO.as_slice()),
        (IDS, false, (0, 0), SOLO.as_slice()),
        (IDS, true, (1, 0), SOLO.as_slice()),
        (IDS, true, (0, 0), truncated.as_slice()),
    ] {
        assert!(
            claim_solo_probe_interfaces(ids, high, callback, bytes, &mut bus)
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(bus.calls, [] as [Call; 0]);
}

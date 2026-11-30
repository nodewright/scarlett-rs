use audio_proto::{Capability, DeviceCaps};

const ASSIGNED: [(Capability, u32); 10] = [
    (Capability::MicAir, 0),
    (Capability::InstHiZ, 1),
    (Capability::DirectMonitor, 2),
    (Capability::MsdModeLock, 3),
    (Capability::HardwareMeters, 4),
    (Capability::SpiPreampGain, 16),
    (Capability::Phantom48V, 17),
    (Capability::VariableGuitarZ, 18),
    (Capability::ReampMatrix, 19),
    (Capability::OnboardDsp, 20),
];

#[test]
fn recognizes_only_the_advertised_capability() {
    for bit in 0..u64::BITS {
        let caps = DeviceCaps(1 << bit);
        for (capability, assigned) in ASSIGNED {
            assert_eq!(
                caps.supports(capability),
                bit == assigned,
                "capability must depend only on its assigned bit: {capability:?} with bit {bit}"
            );
        }
        assert_eq!(caps.0, 1 << bit, "preserve unknown bits for newer peers");
    }
}

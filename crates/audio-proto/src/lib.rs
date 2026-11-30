//! Transport-independent capability vocabulary shared by drivers and clients.
#![no_std]
#![forbid(unsafe_code)]

/// Capability bits from `DeviceInfo`. Unknown bits are retained for newer peers.
/// This is the decoded mask; the containing wire layout is specified separately.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DeviceCaps(pub u64);

const _: () = {
    assert!(size_of::<DeviceCaps>() == size_of::<u64>());
    assert!(align_of::<DeviceCaps>() == align_of::<u64>());
};

/// Named capabilities a client of this protocol version understands.
/// The discriminants are bit positions in the mask, not control command IDs.
#[repr(u8)]
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Capability {
    /// Air mode on the mic preamp.
    MicAir = 0,
    /// Switchable instrument high impedance.
    InstHiZ = 1,
    /// Hardware direct monitoring.
    DirectMonitor = 2,
    /// MSD / Easy Start mode control.
    MsdModeLock = 3,
    /// Hardware level meters.
    HardwareMeters = 4,
    /// SPI-controlled preamp gain.
    SpiPreampGain = 16,
    /// Switchable 48 V phantom power.
    Phantom48V = 17,
    /// Variable guitar input impedance.
    VariableGuitarZ = 18,
    /// Re-amp routing matrix.
    ReampMatrix = 19,
    /// Onboard signal processing.
    OnboardDsp = 20,
}

/// Air mode mask.
pub const CAP_MIC_AIR: u64 = 0;
/// Switchable instrument impedance mask.
pub const CAP_INST_HIZ: u64 = 0;
/// Hardware direct monitoring mask.
pub const CAP_DIRECT_MONITOR: u64 = 0;
/// MSD / Easy Start control mask.
pub const CAP_MSD_MODE_LOCK: u64 = 0;
/// Hardware meters mask.
pub const CAP_HW_METERS: u64 = 0;
/// SPI preamp gain mask.
pub const CAP_SPI_PREAMP_GAIN: u64 = 0;
/// Switchable phantom power mask.
pub const CAP_PHANTOM_48V_SW: u64 = 0;
/// Variable guitar impedance mask.
pub const CAP_VAR_GUITAR_Z: u64 = 0;
/// Re-amp matrix mask.
pub const CAP_REAMP_MATRIX: u64 = 0;
/// Onboard DSP mask.
pub const CAP_ONBOARD_DSP: u64 = 0;

impl DeviceCaps {
    /// Whether the device advertises this specific capability.
    #[must_use]
    pub const fn supports(self, capability: Capability) -> bool {
        self.0 & (1 << capability as u8) != 0
    }
}

#[cfg(kani)]
mod proofs {
    use super::{Capability, DeviceCaps};

    #[kani::proof]
    fn capability_queries_ignore_unrelated_bits() {
        let raw: u64 = kani::any();
        let capability: Capability = kani::any();
        let bit = match capability {
            Capability::MicAir => 0x01,
            Capability::InstHiZ => 0x02,
            Capability::DirectMonitor => 0x04,
            Capability::MsdModeLock => 0x08,
            Capability::HardwareMeters => 0x10,
            Capability::SpiPreampGain => 0x0001_0000,
            Capability::Phantom48V => 0x0002_0000,
            Capability::VariableGuitarZ => 0x0004_0000,
            Capability::ReampMatrix => 0x0008_0000,
            Capability::OnboardDsp => 0x0010_0000,
        };
        let supports = DeviceCaps(raw).supports(capability);
        kani::assert(supports == (raw & bit != 0), "exact ABI-02 capability bit");
        kani::cover!(raw == 1 << 63 && !supports);
        kani::cover!(raw == (1 << 63) | 0x0010_0000 && supports);
    }
}

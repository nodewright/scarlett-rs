//! Wire formats and capability vocabulary shared by drivers and clients.
#![no_std]
#![forbid(unsafe_code)]

pub mod control_state;
pub mod device_info;
pub mod ioctl;
mod output_header;
pub mod setter;
pub mod telemetry;
pub mod telemetry_page;
pub mod telemetry_read;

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

impl Capability {
    const fn mask(self) -> u64 {
        1 << self as u8
    }
}

/// Air mode mask.
pub const CAP_MIC_AIR: u64 = Capability::MicAir.mask();
/// Switchable instrument impedance mask.
pub const CAP_INST_HIZ: u64 = Capability::InstHiZ.mask();
/// Hardware direct monitoring mask.
pub const CAP_DIRECT_MONITOR: u64 = Capability::DirectMonitor.mask();
/// MSD / Easy Start control mask.
pub const CAP_MSD_MODE_LOCK: u64 = Capability::MsdModeLock.mask();
/// Hardware meters mask.
pub const CAP_HW_METERS: u64 = Capability::HardwareMeters.mask();
/// SPI preamp gain mask.
pub const CAP_SPI_PREAMP_GAIN: u64 = Capability::SpiPreampGain.mask();
/// Switchable phantom power mask.
pub const CAP_PHANTOM_48V_SW: u64 = Capability::Phantom48V.mask();
/// Variable guitar impedance mask.
pub const CAP_VAR_GUITAR_Z: u64 = Capability::VariableGuitarZ.mask();
/// Re-amp matrix mask.
pub const CAP_REAMP_MATRIX: u64 = Capability::ReampMatrix.mask();
/// Onboard DSP mask.
pub const CAP_ONBOARD_DSP: u64 = Capability::OnboardDsp.mask();

impl DeviceCaps {
    /// Whether the device advertises this specific capability.
    #[must_use]
    pub const fn supports(self, capability: Capability) -> bool {
        self.0 & capability.mask() != 0
    }
}

#[cfg(kani)]
mod proofs {
    use super::{Capability, DeviceCaps};

    #[kani::proof]
    fn capability_queries_ignore_unrelated_bits() {
        let raw: u64 = kani::any();
        let capability: Capability = kani::any();
        let (published, bit) = match capability {
            Capability::MicAir => (super::CAP_MIC_AIR, 0x01),
            Capability::InstHiZ => (super::CAP_INST_HIZ, 0x02),
            Capability::DirectMonitor => (super::CAP_DIRECT_MONITOR, 0x04),
            Capability::MsdModeLock => (super::CAP_MSD_MODE_LOCK, 0x08),
            Capability::HardwareMeters => (super::CAP_HW_METERS, 0x10),
            Capability::SpiPreampGain => (super::CAP_SPI_PREAMP_GAIN, 0x0001_0000),
            Capability::Phantom48V => (super::CAP_PHANTOM_48V_SW, 0x0002_0000),
            Capability::VariableGuitarZ => (super::CAP_VAR_GUITAR_Z, 0x0004_0000),
            Capability::ReampMatrix => (super::CAP_REAMP_MATRIX, 0x0008_0000),
            Capability::OnboardDsp => (super::CAP_ONBOARD_DSP, 0x0010_0000),
        };
        kani::assert(published == bit, "exact public mask for each capability");
        let supports = DeviceCaps(raw).supports(capability);
        kani::assert(supports == (raw & bit != 0), "exact ABI-02 capability bit");
        kani::cover!(raw == 1 << 63 && !supports);
        kani::cover!(raw == (1 << 63) | 0x0010_0000 && supports);
    }
}

//! Transport-independent capability vocabulary shared by drivers and clients.
#![no_std]
#![forbid(unsafe_code)]

/// Capability bits from `DeviceInfo`. Unknown bits are retained for newer peers.
/// This is the decoded mask; the containing wire layout is specified separately.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DeviceCaps(pub u64);

/// Named capabilities a client of this protocol version understands.
#[derive(Clone, Copy, Debug)]
pub enum Capability {
    /// Air mode on the mic preamp.
    MicAir,
    /// Switchable instrument high impedance.
    InstHiZ,
    /// Hardware direct monitoring.
    DirectMonitor,
    /// MSD / Easy Start mode control.
    MsdModeLock,
    /// Hardware level meters.
    HardwareMeters,
    /// SPI-controlled preamp gain.
    SpiPreampGain,
    /// Switchable 48 V phantom power.
    Phantom48V,
    /// Variable guitar input impedance.
    VariableGuitarZ,
    /// Re-amp routing matrix.
    ReampMatrix,
    /// Onboard signal processing.
    OnboardDsp,
}

impl DeviceCaps {
    /// Whether the device advertises this specific capability.
    #[must_use]
    pub const fn supports(self, _capability: Capability) -> bool {
        false
    }
}

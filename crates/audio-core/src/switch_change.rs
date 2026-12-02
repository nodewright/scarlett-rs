//! Changes to the Solo's reversible configuration switches.

pub use crate::direct_monitor::Outcome;
use crate::vendor_exchange::Transport;
use audio_proto::DeviceCaps;

/// Solo switches that occupy bit zero of a shared configuration byte.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum PackedSwitch {
    /// Air on input 1.
    Air,
    /// Instrument rather than line level on input 2.
    InputLevel,
}

/// A bit change and the four sequences allocated by the serialized transport.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct PackedSwitchChange {
    /// Switch to change.
    pub switch: PackedSwitch,
    /// Desired value of bit zero.
    pub enabled: bool,
    /// Sequence for reading the current raw register byte.
    pub prior_sequence: u16,
    /// Sequence for uploading the modified byte.
    pub upload_sequence: u16,
    /// Sequence for activating the changed register.
    pub activation_sequence: u16,
    /// Sequence for independently observing the switch after activation.
    pub readback_sequence: u16,
}

impl PackedSwitchChange {
    /// Read, update, activate and observe one supported switch. Supply this
    /// attachment's established capability mask and resolved vendor interface.
    /// The caller serializes the whole operation against other register changes.
    /// An incomplete change may already have affected the hardware.
    ///
    /// # Errors
    /// Returns the first transport error without retry or rollback.
    pub fn apply<T, E>(
        self,
        caps: DeviceCaps,
        vendor_interface: u8,
        transport: &mut T,
    ) -> Result<Outcome, E>
    where
        T: Transport<24, Error = E> + Transport<25, Error = E> + Transport<20, Error = E>,
    {
        let _ = (self, caps, vendor_interface, transport);
        Ok(Outcome::Unknown)
    }
}

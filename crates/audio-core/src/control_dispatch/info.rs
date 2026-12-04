use crate::{SoloStreamClock, clock_exchange::ClockReader, packing::UrbPacking};
use audio_proto::{
    DeviceCaps,
    device_info::{DeviceInfo, Transport},
};

/// Observations borrowed together under the same initialized attachment's
/// lifetime and configuration guards. Only supply device-wide active values;
/// a requested or ambiguous stream setting is not an observation.
pub struct SoloInfoSource<'a, T> {
    /// Host-endian vendor and product IDs of the USB device.
    pub usb_ids: (u16, u16),
    /// Whether negotiated speed is exactly high speed.
    pub high_speed: bool,
    /// Operations established on this attachment.
    pub caps: DeviceCaps,
    /// Resolved source for the active rate, if established.
    pub active_clock: Option<SoloStreamClock>,
    /// Applied, active grouping, independent of clock readback.
    pub active_packing: Option<UrbPacking>,
    /// Established active period size in frames.
    pub active_period_frames: Option<u32>,
    /// Serialized backend with access to the active source on this device.
    pub reader: &'a mut T,
}

/// Host-side rejection or transfer failure from the Solo info query.
#[derive(Debug, Eq, PartialEq)]
pub enum GetInfoError<E> {
    /// The caller could not borrow the file's live attachment.
    Disconnected,
    /// USB IDs or negotiated speed do not match this Solo.
    UnsupportedDevice,
    /// Current-frequency read failed on the live source.
    Clock(E),
}

/// Read v1 device information for the calling file's published Solo. The
/// caller excludes unplug and reconfiguration and holds power for any read.
/// Pass `None` after disconnect, even if a new Solo is present at the same port.
///
/// # Errors
/// Reject an absent or unmatched device before I/O. Return a clock transport
/// error without a partial reply.
pub fn get_info<T: ClockReader>(
    source: Option<SoloInfoSource<'_, T>>,
) -> Result<DeviceInfo, GetInfoError<T::Error>> {
    let source = source.ok_or(GetInfoError::Disconnected)?;
    Ok(DeviceInfo::new(
        Transport::Usb {
            ids: Some(source.usb_ids),
            nr_packs: None,
        },
        source.caps,
        None,
        source.active_period_frames,
    ))
}

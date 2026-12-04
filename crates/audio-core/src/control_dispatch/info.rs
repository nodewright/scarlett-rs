use crate::{
    SoloStreamClock, clock_exchange::ClockReader, matches_solo_device, packing::UrbPacking,
};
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
    /// Resolved source for the active rate, if established. The frequency read
    /// reports the source setting, not a measured sample rate or clock lock.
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
    let (vid, pid) = source.usb_ids;
    if !matches_solo_device(vid, pid, source.high_speed) {
        return Err(GetInfoError::UnsupportedDevice);
    }
    let rate = match source.active_clock {
        Some(clock) => clock
            .read_current_rate(source.reader)
            .map_err(GetInfoError::Clock)?,
        None => None,
    };
    Ok(DeviceInfo::new(
        Transport::Usb {
            ids: Some(source.usb_ids),
            nr_packs: source
                .active_packing
                .map(|packing| u32::from(packing.microframes())),
        },
        source.caps,
        rate,
        source.active_period_frames,
    ))
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use audio_proto::device_info::InfoFields;

    struct Reader<'a> {
        setup: Option<[u8; 8]>,
        reply: Result<&'a [u8], u8>,
    }

    impl ClockReader for Reader<'_> {
        type Error = u8;

        fn read(&mut self, setup: [u8; 8]) -> Result<&[u8], u8> {
            assert!(self.setup.replace(setup).is_none());
            self.reply
        }
    }

    #[kani::proof]
    #[kani::unwind(17)]
    fn info_query_admits_only_the_matched_attachment_and_actual_active_fields() {
        let present: bool = kani::any();
        let (vid, pid, high_speed): (u16, u16, bool) = kani::any();
        let caps = DeviceCaps(kani::any());
        let interface = kani::any();
        let id = kani::any();
        let controls = kani::any();
        let clock = kani::any::<bool>().then_some(SoloStreamClock {
            control_interface: interface,
            source_id: id,
            source_controls: controls,
        });
        let packing: Option<UrbPacking> = kani::any();
        let period = kani::any();
        let reply = if kani::any() {
            Ok(kani::arbitrary::any_slice_ref_unbounded::<u8>())
        } else {
            Err(kani::any())
        };
        let mut io = Reader { setup: None, reply };
        let result = get_info(present.then_some(SoloInfoSource {
            usb_ids: (vid, pid),
            high_speed,
            caps,
            active_clock: clock,
            active_packing: packing,
            active_period_frames: period,
            reader: &mut io,
        }));

        let matched = vid == 0x1235 && pid == 0x8211 && high_speed;
        let read = present && matched && clock.is_some() && id != 0 && controls & 1 != 0;
        assert_eq!(
            io.setup,
            read.then_some([0xa1, 1, 0, 1, interface, id, 4, 0])
        );
        if !present {
            assert_eq!(result.err(), Some(GetInfoError::Disconnected));
            return;
        }
        if !matched {
            assert_eq!(result.err(), Some(GetInfoError::UnsupportedDevice));
            kani::cover!(vid == 0x1235 && pid == 0x8211 && !high_speed);
            return;
        }
        let rate = match (read, reply) {
            (true, Err(error)) => {
                assert_eq!(result.err(), Some(GetInfoError::Clock(error)));
                kani::cover!(error != 0);
                return;
            }
            (true, Ok([a, b, c, d])) => match u32::from_le_bytes([*a, *b, *c, *d]) {
                hz @ (44_100 | 48_000 | 88_200 | 96_000 | 176_400 | 192_000) => Some(hz),
                _ => None,
            },
            _ => None,
        };
        let nr_packs = packing.map(|p| match p {
            UrbPacking::One => 1,
            UrbPacking::Two => 2,
            UrbPacking::Four => 4,
        });
        let wire = result.unwrap();
        assert_eq!(
            DeviceInfo::decode(wire.as_bytes()),
            Some(InfoFields {
                transport: 1,
                usb_ids: Some((vid, pid)),
                caps,
                rate_hz: rate,
                nr_packs,
                period_frames: period,
            })
        );
        kani::cover!(rate == Some(192_000) && nr_packs == Some(4) && caps.0 >> 63 == 1);
        kani::cover!(read && rate.is_none() && nr_packs == Some(1));
        kani::cover!(!read && period == Some(0) && nr_packs.is_none());
    }
}

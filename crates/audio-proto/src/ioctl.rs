//! Linux `ioctl` request numbers and payload metadata for `/dev/scarlett0`.

const IOC_NONE: u32 = 0;
const IOC_WRITE: u32 = 1;
const IOC_READ: u32 = 2;

const fn encode_ioc(dir: u32, nr: u32, size: u32) -> u32 {
    (dir << 30) | (size << 16) | ((IOCTL_TYPE as u32) << 8) | nr
}

/// Dedicated Linux `ioctl` type byte (`0xBC`, unallocated in Linux `v7.3`).
pub const IOCTL_TYPE: u8 = 0xBC;

/// Read v1 [`DeviceInfo`](crate::device_info::DeviceInfo) (`_IOR(0xBC, 1, [u8; 64])`).
pub const IOC_GET_INFO: u32 = encode_ioc(IOC_READ, 1, 64);

/// Read v1 [`ControlState`](crate::control_state::ControlState) (`_IOR(0xBC, 2, [u8; 32])`).
pub const IOC_GET_CONTROLS: u32 = encode_ioc(IOC_READ, 2, 32);

/// Apply v1 [`ControlCmd`](crate::setter::ControlCmd) (`_IOW(0xBC, 3, [u8; 16])`).
pub const IOC_SET_CONTROL: u32 = encode_ioc(IOC_WRITE, 3, 16);

/// Apply v1 [`StreamTuning`](crate::setter::StreamTuning) (`_IOW(0xBC, 4, [u8; 16])`).
pub const IOC_SET_STREAM_TUNING: u32 = encode_ioc(IOC_WRITE, 4, 16);

/// Reset resettable telemetry counters (`_IO(0xBC, 5)`).
pub const IOC_RESET_TELEMETRY: u32 = encode_ioc(IOC_NONE, 5, 0);

const _: () = {
    assert!(size_of::<crate::device_info::DeviceInfo>() == 64);
    assert!(size_of::<crate::control_state::ControlState>() == 32);
    assert!(size_of::<crate::setter::ControlCmd>() == 16);
    assert!(size_of::<crate::setter::StreamTuning>() == 16);
    assert!(IOC_GET_INFO == 0x8040_BC01);
    assert!(IOC_GET_CONTROLS == 0x8020_BC02);
    assert!(IOC_SET_CONTROL == 0x4010_BC03);
    assert!(IOC_SET_STREAM_TUNING == 0x4010_BC04);
    assert!(IOC_RESET_TELEMETRY == 0x0000_BC05);
};

/// Decoded v1 `/dev/scarlett0` `ioctl` request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum IoctlRequest {
    /// Query device identity, capabilities and active stream configuration.
    GetInfo,
    /// Query independently verified reversible switch and MSD states.
    GetControls,
    /// Apply one ordinary reversible control switch (`Air`, `Inst`, `DirectMonitor`).
    SetControl,
    /// Configure USB microframe packing and per-direction queue depth while idle.
    SetStreamTuning,
    /// Reset epoch telemetry counters and publish a new epoch snapshot.
    ResetTelemetry,
}

impl IoctlRequest {
    /// Decode an exact v1 Linux `ioctl` command number.
    #[must_use]
    pub const fn decode(cmd: u32) -> Option<Self> {
        match cmd {
            IOC_GET_INFO => Some(Self::GetInfo),
            IOC_GET_CONTROLS => Some(Self::GetControls),
            IOC_SET_CONTROL => Some(Self::SetControl),
            IOC_SET_STREAM_TUNING => Some(Self::SetStreamTuning),
            IOC_RESET_TELEMETRY => Some(Self::ResetTelemetry),
            _ => None,
        }
    }

    /// Exact 32-bit Linux `ioctl` command number for this request.
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Self::GetInfo => IOC_GET_INFO,
            Self::GetControls => IOC_GET_CONTROLS,
            Self::SetControl => IOC_SET_CONTROL,
            Self::SetStreamTuning => IOC_SET_STREAM_TUNING,
            Self::ResetTelemetry => IOC_RESET_TELEMETRY,
        }
    }

    /// Expected wire payload size in bytes encoded in the command number.
    #[must_use]
    pub const fn payload_size(self) -> usize {
        self.input_size() + self.output_size()
    }

    /// Expected userspace input payload size in bytes.
    #[must_use]
    pub const fn input_size(self) -> usize {
        match self {
            Self::GetInfo | Self::GetControls | Self::ResetTelemetry => 0,
            Self::SetControl | Self::SetStreamTuning => 16,
        }
    }

    /// Expected userspace output reply size in bytes.
    #[must_use]
    pub const fn output_size(self) -> usize {
        match self {
            Self::GetInfo => 64,
            Self::GetControls => 32,
            Self::SetControl | Self::SetStreamTuning | Self::ResetTelemetry => 0,
        }
    }

    /// Whether the operation mutates attachment state and requires write access.
    #[must_use]
    pub const fn requires_write(self) -> bool {
        match self {
            Self::GetInfo | Self::GetControls => false,
            Self::SetControl | Self::SetStreamTuning | Self::ResetTelemetry => true,
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn v1_ioctl_commands_decode_only_exact_encoded_requests() {
        let raw: u32 = kani::any();
        let dir = raw >> 30;
        let size = (raw >> 16) & 0x3fff;
        let kind = (raw >> 8) & 0xff;
        let nr = raw & 0xff;

        let expected = if kind == u32::from(IOCTL_TYPE) {
            match (dir, nr, size) {
                (2, 1, 64) => Some(IoctlRequest::GetInfo),
                (2, 2, 32) => Some(IoctlRequest::GetControls),
                (1, 3, 16) => Some(IoctlRequest::SetControl),
                (1, 4, 16) => Some(IoctlRequest::SetStreamTuning),
                (0, 5, 0) => Some(IoctlRequest::ResetTelemetry),
                _ => None,
            }
        } else {
            None
        };
        let decoded = IoctlRequest::decode(raw);
        assert_eq!(decoded, expected);

        let req: IoctlRequest = kani::any();
        let code = req.code();
        assert_eq!(IoctlRequest::decode(code), Some(req));
        let (in_sz, out_sz, write) = match req {
            IoctlRequest::GetInfo => (0, 64, false),
            IoctlRequest::GetControls => (0, 32, false),
            IoctlRequest::SetControl | IoctlRequest::SetStreamTuning => (16, 0, true),
            IoctlRequest::ResetTelemetry => (0, 0, true),
        };
        assert_eq!(req.input_size(), in_sz);
        assert_eq!(req.output_size(), out_sz);
        assert_eq!(req.payload_size(), in_sz + out_sz);
        assert_eq!(req.requires_write(), write);

        kani::cover!(decoded == Some(IoctlRequest::GetInfo));
        kani::cover!(decoded == Some(IoctlRequest::GetControls));
        kani::cover!(decoded == Some(IoctlRequest::SetControl));
        kani::cover!(decoded == Some(IoctlRequest::SetStreamTuning));
        kani::cover!(decoded == Some(IoctlRequest::ResetTelemetry));
        kani::cover!(kind == u32::from(IOCTL_TYPE) && dir == 2 && nr == 1 && size == 63);
        kani::cover!(kind == u32::from(IOCTL_TYPE) && dir == 1 && nr == 1 && size == 64);
        kani::cover!(kind != u32::from(IOCTL_TYPE) && dir == 2 && nr == 1 && size == 64);
        kani::cover!(kind == u32::from(IOCTL_TYPE) && nr == 6);
    }
}

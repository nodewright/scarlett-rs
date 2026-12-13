//! Linux `ioctl` request numbers and payload metadata for `/dev/scarlett0`.

/// Dedicated Linux `ioctl` type byte (`0xBC`, unallocated in Linux `v7.3`).
pub const IOCTL_TYPE: u8 = 0xBC;

/// Read v1 [`DeviceInfo`](crate::device_info::DeviceInfo) (`_IOR(0xBC, 1, [u8; 64])`).
pub const IOC_GET_INFO: u32 = 0;

/// Read v1 [`ControlState`](crate::control_state::ControlState) (`_IOR(0xBC, 2, [u8; 32])`).
pub const IOC_GET_CONTROLS: u32 = 0;

/// Apply v1 [`ControlCmd`](crate::setter::ControlCmd) (`_IOW(0xBC, 3, [u8; 16])`).
pub const IOC_SET_CONTROL: u32 = 0;

/// Apply v1 [`StreamTuning`](crate::setter::StreamTuning) (`_IOW(0xBC, 4, [u8; 16])`).
pub const IOC_SET_STREAM_TUNING: u32 = 0;

/// Reset resettable telemetry counters (`_IO(0xBC, 5)`).
pub const IOC_RESET_TELEMETRY: u32 = 0;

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
        let _ = cmd;
        None
    }

    /// Exact 32-bit Linux `ioctl` command number for this request.
    #[must_use]
    pub const fn code(self) -> u32 {
        let _ = self;
        0
    }

    /// Expected wire payload size in bytes encoded in the command number.
    #[must_use]
    pub const fn payload_size(self) -> usize {
        let _ = self;
        0
    }

    /// Expected userspace input payload size in bytes.
    #[must_use]
    pub const fn input_size(self) -> usize {
        let _ = self;
        0
    }

    /// Expected userspace output reply size in bytes.
    #[must_use]
    pub const fn output_size(self) -> usize {
        let _ = self;
        0
    }

    /// Whether the operation mutates attachment state and requires write access.
    #[must_use]
    pub const fn requires_write(self) -> bool {
        let _ = self;
        false
    }
}

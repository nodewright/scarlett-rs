use audio_proto::{
    control_state::ControlState,
    device_info::DeviceInfo,
    ioctl::{
        IOC_GET_CONTROLS, IOC_GET_INFO, IOC_RESET_TELEMETRY, IOC_SET_CONTROL,
        IOC_SET_STREAM_TUNING, IOCTL_TYPE, IoctlRequest,
    },
    setter::{ControlCmd, StreamTuning},
};

const IOC_NRBITS: u32 = 8;
const IOC_TYPEBITS: u32 = 8;
const IOC_SIZEBITS: u32 = 14;
const IOC_NRSHIFT: u32 = 0;
const IOC_TYPESHIFT: u32 = IOC_NRSHIFT + IOC_NRBITS;
const IOC_SIZESHIFT: u32 = IOC_TYPESHIFT + IOC_TYPEBITS;
const IOC_DIRSHIFT: u32 = IOC_SIZESHIFT + IOC_SIZEBITS;

const IOC_NONE: u32 = 0;
const IOC_WRITE: u32 = 1;
const IOC_READ: u32 = 2;

const fn linux_ioc(dir: u32, kind: u8, nr: u32, size: u32) -> u32 {
    (dir << IOC_DIRSHIFT) | (size << IOC_SIZESHIFT) | ((kind as u32) << IOC_TYPESHIFT) | nr
}

fn assert_rejects_mutations(dir: u32, nr: u32, size: u32) {
    for wrong_type in [0x00_u8, 0xBB, 0xBD, b'S'] {
        assert_eq!(
            IoctlRequest::decode(linux_ioc(dir, wrong_type, nr, size)),
            None
        );
    }
    for wrong_dir in [IOC_NONE, IOC_WRITE, IOC_READ, IOC_READ | IOC_WRITE] {
        if wrong_dir != dir {
            assert_eq!(
                IoctlRequest::decode(linux_ioc(wrong_dir, IOCTL_TYPE, nr, size)),
                None
            );
        }
    }
    for wrong_size in [size.wrapping_sub(1), size + 1, 0, 1, 65, 0x3fff] {
        let masked_size = wrong_size & 0x3fff;
        if masked_size != size {
            assert_eq!(
                IoctlRequest::decode(linux_ioc(dir, IOCTL_TYPE, nr, masked_size)),
                None
            );
        }
    }
}

#[test]
fn v1_ioctl_numbers_match_linux_generic_encoding_and_reject_unknown() {
    assert_eq!(
        IOC_GET_INFO, 0x8040_BC01,
        "IOC_GET_INFO must match _IOR(0xBC, 1, 64)"
    );
    assert_eq!(IOCTL_TYPE, 0xBC);

    let expected = [
        (
            IoctlRequest::GetInfo,
            IOC_GET_INFO,
            0x8040_BC01_u32,
            IOC_READ,
            1_u32,
            u32::try_from(size_of::<DeviceInfo>()).unwrap(),
            0_usize,
            64_usize,
            false,
        ),
        (
            IoctlRequest::GetControls,
            IOC_GET_CONTROLS,
            0x8020_BC02_u32,
            IOC_READ,
            2,
            u32::try_from(size_of::<ControlState>()).unwrap(),
            0,
            32,
            false,
        ),
        (
            IoctlRequest::SetControl,
            IOC_SET_CONTROL,
            0x4010_BC03_u32,
            IOC_WRITE,
            3,
            u32::try_from(size_of::<ControlCmd>()).unwrap(),
            16,
            0,
            true,
        ),
        (
            IoctlRequest::SetStreamTuning,
            IOC_SET_STREAM_TUNING,
            0x4010_BC04_u32,
            IOC_WRITE,
            4,
            u32::try_from(size_of::<StreamTuning>()).unwrap(),
            16,
            0,
            true,
        ),
        (
            IoctlRequest::ResetTelemetry,
            IOC_RESET_TELEMETRY,
            0x0000_BC05_u32,
            IOC_NONE,
            5,
            0,
            0,
            0,
            true,
        ),
    ];

    for (req, constant, hex, dir, nr, size, in_sz, out_sz, write) in expected {
        assert_eq!(constant, hex);
        assert_eq!(constant, linux_ioc(dir, IOCTL_TYPE, nr, size));
        assert_eq!(req.code(), constant);
        assert_eq!(IoctlRequest::decode(constant), Some(req));
        assert_eq!(req.input_size(), in_sz);
        assert_eq!(req.output_size(), out_sz);
        assert_eq!(req.payload_size(), in_sz + out_sz);
        assert_eq!(req.requires_write(), write);
        assert_rejects_mutations(dir, nr, size);
    }

    // Sequence 0 is unused, and unallocated nr >= 6 (including any persistent MSD slot) is rejected.
    for nr in [0_u32, 6, 7, 0xff] {
        for dir in [IOC_NONE, IOC_WRITE, IOC_READ, IOC_READ | IOC_WRITE] {
            for size in [0_u32, 16, 32, 64] {
                assert_eq!(
                    IoctlRequest::decode(linux_ioc(dir, IOCTL_TYPE, nr, size)),
                    None
                );
            }
        }
    }
}

use audio_proto::{
    CAP_DIRECT_MONITOR, CAP_HW_METERS, CAP_INST_HIZ, CAP_MIC_AIR, CAP_MSD_MODE_LOCK,
    CAP_ONBOARD_DSP, CAP_PHANTOM_48V_SW, CAP_REAMP_MATRIX, CAP_SPI_PREAMP_GAIN, CAP_VAR_GUITAR_Z,
};

#[test]
fn clients_can_use_the_published_raw_masks() {
    let masks: [u64; 10] = [
        CAP_MIC_AIR,
        CAP_INST_HIZ,
        CAP_DIRECT_MONITOR,
        CAP_MSD_MODE_LOCK,
        CAP_HW_METERS,
        CAP_SPI_PREAMP_GAIN,
        CAP_PHANTOM_48V_SW,
        CAP_VAR_GUITAR_Z,
        CAP_REAMP_MATRIX,
        CAP_ONBOARD_DSP,
    ];
    assert_eq!(
        masks,
        [
            1, 2, 4, 8, 16, 0x1_0000, 0x2_0000, 0x4_0000, 0x8_0000, 0x10_0000
        ],
        "raw public constants must be the specified one-bit masks"
    );
}

//! Published v1 telemetry field conventions.

/// Lower-inclusive RX completion jitter bucket edges in ns. The last bin is unbounded.
pub const RX_JITTER_LOWER_NS: [u64; 16] = [
    0, 5_000, 10_000, 15_000, 20_000, 30_000, 40_000, 60_000, 80_000, 100_000, 125_000, 160_000,
    200_000, 250_000, 375_000, 500_000,
];

/// Wire bin for a measured absolute RX completion jitter in nanoseconds.
#[must_use]
pub fn rx_jitter_bin(ns: u64) -> usize {
    // Bin zero starts at zero. Each further edge reached advances one bin.
    RX_JITTER_LOWER_NS[1..].partition_point(|&lower| lower <= ns)
}

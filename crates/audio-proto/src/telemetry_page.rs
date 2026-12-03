//! Private staging image for a stable v1 telemetry publication.

/// Lifecycle state to publish; numeric codes are assigned by SPEC-001.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum DriverState {
    /// No device resources are owned.
    Detached,
    /// Probe is in progress.
    Probing,
    /// Attached without prepared streams.
    Idle,
    /// Ready for explicit start.
    Prepared,
    /// Accepting stream submissions.
    Running,
    /// Suspend is draining resources.
    Suspending,
    /// Xrun recovery is draining.
    Recovering,
    /// Control restoration failed.
    Faulted,
    /// Normal stop is draining.
    Stopping,
    /// Quiescent in suspend.
    Suspended,
    /// Disconnect teardown is in progress.
    Disconnecting,
}

/// Consecutive RX completion intervals, in nanoseconds within this epoch.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct RxIntervals {
    /// Most recent complete interval.
    pub last: u64,
    /// Shortest observed interval.
    pub min: u64,
    /// Longest observed interval.
    pub max: u64,
    /// Arithmetic mean rounded down.
    pub mean: u64,
}

/// Observations already sampled by one publisher. `None` means unavailable.
#[derive(Default)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct TelemetryMetrics {
    /// Completed USB RX URBs since reset.
    pub rx_urbs: Option<u64>,
    /// Completed USB TX URBs since reset.
    pub tx_urbs: Option<u64>,
    /// Capture xruns since reset.
    pub capture_xruns: Option<u64>,
    /// Playback xruns since reset.
    pub playback_xruns: Option<u64>,
    /// Complete RX interval statistics since reset.
    pub intervals: Option<RxIntervals>,
    /// Contiguous RX completion jitter counts in wire order.
    pub jitter: Option<[u64; 16]>,
    /// Thousandths of a ppm against `CLOCK_MONOTONIC_RAW`, positive if faster.
    pub drift_millippm: Option<i32>,
    /// Programmed nominal frames per microframe, Q16.16.
    pub nominal_q16_16: Option<u32>,
    /// Independently measured frames per microframe, Q16.16.
    pub measured_q16_16: Option<u32>,
    /// Input 1 and 2 peak magnitudes for this window; saturate to nonnegative Q31.
    pub peaks: [Option<u32>; 2],
    /// Capture xruns over this attachment's lifetime.
    pub lifetime_capture_xruns: Option<u64>,
    /// Playback xruns over this attachment's lifetime.
    pub lifetime_playback_xruns: Option<u64>,
}

/// Fixed v1 wire storage. Page alignment is the mapping owner's responsibility.
#[repr(C, align(8))]
pub struct TelemetryPage {
    /// Entire 4096-byte envelope. Initial contents may belong to a prior use.
    pub bytes: [u8; 4096],
}

impl TelemetryPage {
    /// Encode into privately owned storage. Refuse an odd generation without
    /// modifying the destination. Never use this as a live mmap write protocol.
    #[must_use]
    pub fn encode(
        &mut self,
        generation: u64,
        epoch: u64,
        state: DriverState,
        metrics: &TelemetryMetrics,
    ) -> bool {
        let _ = (generation, epoch, state, metrics);
        false
    }
}

//! Private staging image for a stable v1 telemetry publication.
use crate::output_header::{MAGIC, VERSION};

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

impl DriverState {
    const fn code(self) -> u32 {
        match self {
            Self::Detached => 0,
            Self::Probing => 1,
            Self::Idle => 2,
            Self::Prepared => 3,
            Self::Running => 4,
            Self::Suspending => 5,
            Self::Recovering => 6,
            Self::Faulted => 7,
            Self::Stopping => 8,
            Self::Suspended => 9,
            Self::Disconnecting => 10,
        }
    }
}

/// Consecutive RX completion intervals, in nanoseconds within this epoch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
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
        if generation & 1 != 0 {
            return false;
        }
        self.bytes = [0; 4096];
        self.put(0, MAGIC.to_le_bytes());
        self.put(4, VERSION.to_le_bytes());
        self.put(8, 272_u32.to_le_bytes());
        self.put(16, generation.to_le_bytes());
        self.put(24, epoch.to_le_bytes());
        self.put(32, state.code().to_le_bytes());

        let mut valid = self.counter(40, 0, metrics.rx_urbs);
        valid |= self.counter(48, 1, metrics.tx_urbs);
        valid |= self.counter(56, 2, metrics.capture_xruns);
        valid |= self.counter(64, 3, metrics.playback_xruns);
        if let Some(stats) = metrics.intervals {
            self.put(72, stats.last.to_le_bytes());
            self.put(80, stats.min.to_le_bytes());
            self.put(88, stats.max.to_le_bytes());
            self.put(96, stats.mean.to_le_bytes());
            valid |= 1 << 4;
        }
        if let Some(counts) = &metrics.jitter {
            for (i, count) in counts.iter().enumerate() {
                self.put(104 + 8 * i, count.to_le_bytes());
            }
            valid |= 1 << 5;
        }
        if let Some(drift) = metrics.drift_millippm {
            self.put(232, drift.to_le_bytes());
            valid |= 1 << 6;
        }
        valid |= self.metric(236, 7, metrics.nominal_q16_16);
        valid |= self.metric(240, 8, metrics.measured_q16_16);
        let q31 = |magnitude: u32| magnitude.min(i32::MAX as u32);
        valid |= self.metric(244, 9, metrics.peaks[0].map(q31));
        valid |= self.metric(248, 10, metrics.peaks[1].map(q31));
        valid |= self.counter(256, 11, metrics.lifetime_capture_xruns);
        valid |= self.counter(264, 12, metrics.lifetime_playback_xruns);
        self.put(36, valid.to_le_bytes());
        true
    }

    fn put<const N: usize>(&mut self, offset: usize, bytes: [u8; N]) {
        self.bytes[offset..offset + N].copy_from_slice(&bytes);
    }

    fn counter(&mut self, offset: usize, bit: u32, count: Option<u64>) -> u32 {
        if let Some(value) = count {
            self.put(offset, value.to_le_bytes());
            1 << bit
        } else {
            0
        }
    }

    fn metric(&mut self, offset: usize, bit: u32, observation: Option<u32>) -> u32 {
        if let Some(value) = observation {
            self.put(offset, value.to_le_bytes());
            1 << bit
        } else {
            0
        }
    }
}

const _: () = {
    assert!(size_of::<TelemetryPage>() == 4096 && align_of::<TelemetryPage>() == 8);
    assert!(core::mem::offset_of!(TelemetryPage, bytes) == 0);
};

#[cfg(kani)]
mod proofs {
    use super::*;

    fn word(b: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
    }

    fn wide(b: &[u8], at: usize) -> u64 {
        u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
    }

    #[kani::proof]
    fn stable_image_has_exact_v1_fields_and_initialized_tail() {
        let metrics: TelemetryMetrics = kani::any();
        let generation: u64 = kani::any();
        kani::assume(generation % 2 == 0);
        let epoch: u64 = kani::any();
        let state: DriverState = kani::any();
        let mut page = TelemetryPage { bytes: kani::any() };
        assert!(page.encode(generation, epoch, state, &metrics));
        let b = &page.bytes;
        assert_eq!(
            b[..16],
            [
                0x53, 0x52, 0x43, 0x53, 0, 0, 1, 0, 0x10, 1, 0, 0, 0, 0, 0, 0
            ]
        );
        assert_eq!(wide(b, 16), generation);
        assert_eq!(wide(b, 24), epoch);
        let states = [
            DriverState::Detached,
            DriverState::Probing,
            DriverState::Idle,
            DriverState::Prepared,
            DriverState::Running,
            DriverState::Suspending,
            DriverState::Recovering,
            DriverState::Faulted,
            DriverState::Stopping,
            DriverState::Suspended,
            DriverState::Disconnecting,
        ];
        assert_eq!(states.get(word(b, 32) as usize), Some(&state));
        let flags = word(b, 36);
        assert_eq!(flags >> 13, 0);
        // Check the fixed wire fields directly to bound verifier memory.
        let valid = |mask| flags & mask != 0u32;
        assert_eq!(valid(0x001), metrics.rx_urbs.is_some());
        assert_eq!(valid(0x002), metrics.tx_urbs.is_some());
        assert_eq!(valid(0x004), metrics.capture_xruns.is_some());
        assert_eq!(valid(0x008), metrics.playback_xruns.is_some());
        assert_eq!(valid(0x010), metrics.intervals.is_some());
        assert_eq!(valid(0x020), metrics.jitter.is_some());
        assert_eq!(valid(0x040), metrics.drift_millippm.is_some());
        assert_eq!(valid(0x080), metrics.nominal_q16_16.is_some());
        assert_eq!(valid(0x100), metrics.measured_q16_16.is_some());
        assert_eq!(valid(0x200), metrics.peaks[0].is_some());
        assert_eq!(valid(0x400), metrics.peaks[1].is_some());
        assert_eq!(valid(0x800), metrics.lifetime_capture_xruns.is_some());
        assert_eq!(valid(0x1000), metrics.lifetime_playback_xruns.is_some());
        assert_eq!(wide(b, 40), metrics.rx_urbs.unwrap_or_default());
        assert_eq!(wide(b, 48), metrics.tx_urbs.unwrap_or_default());
        assert_eq!(wide(b, 56), metrics.capture_xruns.unwrap_or_default());
        assert_eq!(wide(b, 64), metrics.playback_xruns.unwrap_or_default());
        assert_eq!(
            wide(b, 256),
            metrics.lifetime_capture_xruns.unwrap_or_default()
        );
        assert_eq!(
            wide(b, 264),
            metrics.lifetime_playback_xruns.unwrap_or_default()
        );
        let stats = metrics.intervals;
        assert_eq!(wide(b, 72), stats.map_or(0, |s| s.last));
        assert_eq!(wide(b, 80), stats.map_or(0, |s| s.min));
        assert_eq!(wide(b, 88), stats.map_or(0, |s| s.max));
        assert_eq!(wide(b, 96), stats.map_or(0, |s| s.mean));
        let bucket: usize = kani::any();
        kani::assume(bucket < 16);
        assert_eq!(
            wide(b, 104 + 8 * bucket),
            metrics.jitter.map_or(0, |counts| counts[bucket])
        );
        assert_eq!(
            word(b, 232).cast_signed(),
            metrics.drift_millippm.unwrap_or_default()
        );
        assert_eq!(word(b, 236), metrics.nominal_q16_16.unwrap_or_default());
        assert_eq!(word(b, 240), metrics.measured_q16_16.unwrap_or_default());
        let peak = |p: Option<u32>| i32::try_from(p.unwrap_or_default()).unwrap_or(i32::MAX);
        assert_eq!(word(b, 244).cast_signed(), peak(metrics.peaks[0]));
        assert_eq!(word(b, 248).cast_signed(), peak(metrics.peaks[1]));
        assert_eq!(word(b, 252), 0);
        let tail: usize = kani::any();
        kani::assume((272..4096).contains(&tail));
        assert_eq!(b[tail], 0);
        kani::cover!(flags == 0 && state == DriverState::Detached);
        kani::cover!(flags == 0x1fff && bucket == 15 && tail == 4095);
        kani::cover!(flags == 128 && metrics.nominal_q16_16 == Some(0));
    }

    #[kani::proof]
    fn odd_generation_preserves_entire_destination() {
        let generation: u64 = kani::any();
        kani::assume(generation % 2 == 1);
        let mut page = TelemetryPage { bytes: kani::any() };
        let index: usize = kani::any();
        kani::assume(index < 4096);
        let before = page.bytes[index];
        assert!(!page.encode(generation, kani::any(), kani::any(), &kani::any()));
        assert_eq!(page.bytes[index], before);
        kani::cover!(generation == u64::MAX && index == 4095 && before != 0);
    }
}

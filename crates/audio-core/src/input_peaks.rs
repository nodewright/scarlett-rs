//! Input magnitudes for one telemetry publication window.

/// Observations owned by one serialized capture meter.
#[derive(Default)]
pub struct InputPeakWindow {
    peaks: [Option<u32>; 2],
}

impl InputPeakWindow {
    /// Observe signed Q31 samples, in input 1 / input 2 order.
    pub fn record(&mut self, samples: [Option<i32>; 2]) {
        self.peaks = samples.map(|s| s.map(|v| v.saturating_abs() as u32));
    }

    /// Return the completed window and start an empty one.
    #[must_use]
    pub fn take(&mut self) -> [Option<u32>; 2] {
        core::mem::take(&mut self.peaks)
    }
}

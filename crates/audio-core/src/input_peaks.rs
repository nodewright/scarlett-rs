//! Input magnitudes for one telemetry publication window.

/// Observations owned by one serialized capture meter. Feed only admitted
/// samples; the caller orders capture, publication and reset for this owner.
#[derive(Default)]
pub struct InputPeakWindow {
    peaks: [Option<u32>; 2],
}

impl InputPeakWindow {
    /// Observe signed Q31 samples, in input 1 / input 2 order. A missing
    /// input adds no observation; a zero is a measured magnitude.
    pub fn record(&mut self, samples: [Option<i32>; 2]) {
        for (peak, sample) in self.peaks.iter_mut().zip(samples) {
            if let Some(value) = sample {
                let magnitude = value.saturating_abs() as u32;
                *peak = Some(magnitude.max(peak.unwrap_or(0)));
            }
        }
    }

    /// Return the completed window for `TelemetryMetrics::peaks` and start
    /// an empty window. On epoch reset, discard the returned old observations.
    #[must_use]
    pub fn take(&mut self) -> [Option<u32>; 2] {
        core::mem::take(&mut self.peaks)
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(3)]
    fn a_window_retains_only_the_observed_per_input_maxima() {
        let prior: [Option<u32>; 2] = kani::any();
        let samples: [Option<i32>; 2] = kani::any();
        // Every stored magnitude was previously clamped to nonnegative Q31.
        kani::assume(prior.iter().flatten().all(|p| *p <= i32::MAX as u32));
        let mut window = InputPeakWindow { peaks: prior };
        window.record(samples);
        let observed = window.take();
        for i in 0..2 {
            let expected = match samples[i] {
                None => prior[i],
                Some(s) => {
                    let absolute = i64::from(s).abs().min(i64::from(i32::MAX));
                    Some(absolute.max(i64::from(prior[i].unwrap_or(0))) as u32)
                }
            };
            assert_eq!(observed[i], expected);
        }
        assert_eq!(window.take(), [None, None]);
        kani::cover!(observed == [None, Some(0)]);
        kani::cover!(samples[0] == Some(i32::MIN) && prior[1].is_some() && samples[1].is_none());
        kani::cover!(prior[0] == Some(100) && samples[0] == Some(-99));
    }
}

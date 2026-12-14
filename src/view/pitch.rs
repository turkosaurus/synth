//! The scope's pitch, found in the samples it reads: the McLeod pitch
//! method's normalised square difference, its autocorrelation taken with
//! `realfft` on the UI thread.

use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{ComplexToReal, FftError, RealFftPlanner, RealToComplex};

/// Finds the pitch of a source's newest samples, between `floor` and `ceil` hz.
pub(crate) struct Pitch {
    floor: f32,
    ceil: f32,
    /// the least normalised correlation a period must reach to be a pitch
    clarity: f32,
    sample_rate: f32,
    forward: Arc<dyn RealToComplex<f32>>,
    inverse: Arc<dyn ComplexToReal<f32>>,
    signal: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    /// unscaled autocorrelation by lag
    correlation: Vec<f32>,
    nsdf: Vec<f32>,
}

impl Pitch {
    pub(crate) fn new(floor: f32, ceil: f32, clarity: f32, sample_rate: f32) -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let mut pitch = Self {
            floor,
            ceil,
            clarity,
            sample_rate,
            forward: planner.plan_fft_forward(2),
            inverse: planner.plan_fft_inverse(2),
            signal: Vec::new(),
            spectrum: Vec::new(),
            scratch: Vec::new(),
            correlation: Vec::new(),
            nsdf: Vec::new(),
        };
        pitch.plan(sample_rate);
        pitch
    }

    /// Sized for two periods of `floor`, zero-padded to twice that so the
    /// circular correlation does not wrap; run again only when the source's
    /// rate changes.
    fn plan(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        let size = (4.0 * sample_rate / self.floor).ceil() as usize;
        let size = size.next_power_of_two().max(4);
        let mut planner = RealFftPlanner::<f32>::new();
        self.forward = planner.plan_fft_forward(size);
        self.inverse = planner.plan_fft_inverse(size);
        self.signal = self.forward.make_input_vec();
        self.spectrum = self.forward.make_output_vec();
        let scratch = self
            .forward
            .get_scratch_len()
            .max(self.inverse.get_scratch_len());
        self.scratch = vec![Complex::default(); scratch];
        self.correlation = self.inverse.make_output_vec();
        self.nsdf = vec![0.0; size / 2];
    }

    /// The pitch of the newest of `recent`, oldest first, or `None` when
    /// no period is clear enough.
    pub(crate) fn find(
        &mut self,
        recent: &[f32],
        sample_rate: f32,
    ) -> Result<Option<f32>, FftError> {
        if sample_rate != self.sample_rate {
            self.plan(sample_rate);
        }
        let size = self.signal.len();
        let newest = &recent[recent.len().saturating_sub(size / 2)..];
        let len = newest.len();
        // a period needs two of itself to compare
        let longest = ((sample_rate / self.floor) as usize).min(len / 2);
        let shortest = ((sample_rate / self.ceil) as usize).max(1);
        if shortest >= longest {
            return Ok(None);
        }

        // a DC offset correlates at every lag, hiding the period
        let mean = newest.iter().sum::<f32>() / len as f32;
        for (signal, sample) in self.signal.iter_mut().zip(newest) {
            *signal = sample - mean;
        }
        self.signal[len..].fill(0.0);
        let energy: f32 = self.signal[..len].iter().map(|x| x * x).sum();
        if energy <= f32::EPSILON {
            return Ok(None);
        }

        self.forward.process_with_scratch(
            &mut self.signal,
            &mut self.spectrum,
            &mut self.scratch,
        )?;
        for bin in &mut self.spectrum {
            *bin = Complex::new(bin.norm_sqr(), 0.0);
        }
        self.inverse.process_with_scratch(
            &mut self.spectrum,
            &mut self.correlation,
            &mut self.scratch,
        )?;

        // the forward pass consumed the signal, so its energy at each lag is
        // walked from the edges of `newest` instead
        let scale = 1.0 / size as f32;
        let mut squares = 2.0 * energy;
        for lag in 0..=longest {
            if lag > 0 {
                let early = newest[lag - 1] - mean;
                let late = newest[len - lag] - mean;
                squares -= early * early + late * late;
            }
            self.nsdf[lag] = if squares > f32::EPSILON {
                2.0 * self.correlation[lag] * scale / squares
            } else {
                0.0
            };
        }

        Ok(self
            .period(shortest, longest)
            .map(|period| sample_rate / period))
    }

    /// The first key maximum at least `clarity`, interpolated between lags.
    /// A key maximum is the highest point of a run of positive correlation
    /// after the zero-lag lobe has fallen below zero.
    fn period(&self, shortest: usize, longest: usize) -> Option<f32> {
        let nsdf = &self.nsdf[..=longest];
        let mut lag = nsdf.iter().position(|v| *v < 0.0)?;
        while lag < longest {
            let start = lag + nsdf[lag..].iter().position(|v| *v > 0.0)?;
            let end = nsdf[start..]
                .iter()
                .position(|v| *v <= 0.0)
                .map_or(nsdf.len(), |run| start + run);
            let (peak, value) =
                nsdf[start..end]
                    .iter()
                    .enumerate()
                    .fold((start, f32::MIN), |best, (i, v)| {
                        if *v > best.1 {
                            (start + i, *v)
                        } else {
                            best
                        }
                    });
            // a period shorter than `shortest` is a pitch above `ceil`,
            // not a cue to settle for one of its subharmonics
            if value >= self.clarity {
                return (peak >= shortest).then(|| refine(nsdf, peak));
            }
            lag = end;
        }
        None
    }

    /// Where `hz` sits from `floor` (0) to `ceil` (1) on a log scale.
    pub(crate) fn height(&self, hz: f32) -> f32 {
        ((hz / self.floor).ln() / (self.ceil / self.floor).ln()).clamp(0.0, 1.0)
    }
}

/// The vertex of the parabola through `peak` and its neighbours.
fn refine(nsdf: &[f32], peak: usize) -> f32 {
    let (Some(&before), Some(&after)) = (nsdf.get(peak.wrapping_sub(1)), nsdf.get(peak + 1)) else {
        return peak as f32;
    };
    let at = nsdf[peak];
    let bend = before - 2.0 * at + after;
    if bend.abs() <= f32::EPSILON {
        return peak as f32;
    }
    peak as f32 + 0.5 * (before - after) / bend
}

#[cfg(test)]
mod tests;

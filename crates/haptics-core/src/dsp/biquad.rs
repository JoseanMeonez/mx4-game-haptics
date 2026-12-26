use core::f32::consts::{FRAC_1_SQRT_2, TAU};

const CUTOFF_EPSILON_HZ: f32 = 0.01;

/// Second-order Butterworth low-pass filter using Direct Form II Transposed.
/// Runs in O(1) time per sample with zero heap allocations.
#[derive(Debug, Clone, Copy)]
pub struct BiquadLowPass {
    sample_rate: f32,
    cutoff_hz: f32,
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl BiquadLowPass {
    #[must_use]
    pub fn new(sample_rate: f32, cutoff_hz: f32) -> Self {
        let safe_rate = sample_rate.max(1.0);
        let safe_cutoff = clamp_cutoff(safe_rate, cutoff_hz);
        let mut filter = Self {
            sample_rate: safe_rate,
            cutoff_hz: safe_cutoff,
            b0: 0.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        };
        filter.recompute_coefficients(safe_cutoff);
        filter
    }

    pub fn set_cutoff(&mut self, cutoff_hz: f32) {
        let clamped = clamp_cutoff(self.sample_rate, cutoff_hz);
        if (clamped - self.cutoff_hz).abs() < CUTOFF_EPSILON_HZ {
            return;
        }
        self.cutoff_hz = clamped;
        self.recompute_coefficients(clamped);
    }

    pub fn process_sample(&mut self, input: f32) -> f32 {
        let output = self.b0 * input + self.z1;
        self.z1 = self.b1 * input - self.a1 * output + self.z2;
        self.z2 = self.b2 * input - self.a2 * output;
        output
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    fn recompute_coefficients(&mut self, cutoff_hz: f32) {
        let omega = TAU * cutoff_hz / self.sample_rate;
        let (sin_w, cos_w) = omega.sin_cos();
        let alpha = sin_w / (2.0 * FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let b1 = (1.0 - cos_w) / a0;
        let b0 = b1 * 0.5;
        self.b0 = b0;
        self.b1 = b1;
        self.b2 = b0;
        self.a1 = (-2.0 * cos_w) / a0;
        self.a2 = (1.0 - alpha) / a0;
    }
}

fn clamp_cutoff(sample_rate: f32, cutoff_hz: f32) -> f32 {
    let max_cutoff = sample_rate * 0.45;
    if cutoff_hz.is_finite() {
        cutoff_hz.clamp(1.0, max_cutoff)
    } else {
        120.0_f32.clamp(1.0, max_cutoff)
    }
}

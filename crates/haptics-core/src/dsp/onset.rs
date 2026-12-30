const FAST_TAU_SECS: f32 = 0.012;
const SLOW_TAU_SECS: f32 = 0.045;

/// Dual-envelope transient detector comparing a fast (~12 ms) and slow (~45 ms) follower.
/// Smooths sub-bass half-cycle ripple even at low thresholds (0.02) while crossing threshold in ~1 ms on impacts.
#[derive(Debug, Clone, Copy)]
pub struct OnsetDetector {
    fast_alpha: f32,
    slow_alpha: f32,
    fast_env: f32,
    slow_env: f32,
}

impl OnsetDetector {
    #[must_use]
    pub fn new(sample_rate: f32) -> Self {
        let safe_rate = sample_rate.max(1.0);
        Self {
            fast_alpha: coeff(safe_rate, FAST_TAU_SECS),
            slow_alpha: coeff(safe_rate, SLOW_TAU_SECS),
            fast_env: 0.0,
            slow_env: 0.0,
        }
    }

    pub fn process_sample(&mut self, sample: f32) -> f32 {
        let rect = sample.abs();
        self.fast_env += self.fast_alpha * (rect - self.fast_env);
        self.slow_env += self.slow_alpha * (rect - self.slow_env);
        (self.fast_env - self.slow_env).max(0.0)
    }

    /// Fast (~12 ms) envelope level used as the sustain reference.
    pub fn fast_envelope(&self) -> f32 {
        self.fast_env
    }

    /// `slow / fast` ratio in `0..=1`: low on sudden attacks, high on gradual swells
    /// and on onsets riding over an already-loud sustained bed.
    pub fn slow_over_fast(&self) -> f32 {
        if self.fast_env <= f32::EPSILON {
            0.0
        } else {
            (self.slow_env / self.fast_env).clamp(0.0, 1.0)
        }
    }

    pub fn reset(&mut self) {
        self.fast_env = 0.0;
        self.slow_env = 0.0;
    }
}

fn coeff(sample_rate: f32, tau_secs: f32) -> f32 {
    1.0 - (-1.0 / (sample_rate * tau_secs)).exp()
}

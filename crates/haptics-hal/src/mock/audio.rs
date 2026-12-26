use core::f32::consts::TAU;

/// Deterministic mono waveform generator for hardware-free pipeline testing.
#[derive(Debug, Clone, Copy)]
pub struct SyntheticAudioSource {
    sample_rate: f32,
}

impl SyntheticAudioSource {
    #[must_use]
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate: sample_rate.max(1.0),
        }
    }

    pub fn fill_silence(&self, out: &mut [f32]) {
        out.fill(0.0);
    }

    pub fn fill_burst(&self, out: &mut [f32], freq_hz: f32, amplitude: f32, start_sample: usize) {
        for (i, slot) in out.iter_mut().enumerate() {
            let phase = TAU * freq_hz * (start_sample + i) as f32 / self.sample_rate;
            *slot = amplitude * phase.sin();
        }
    }
}

pub mod biquad;
pub mod onset;

use crate::config::DspParams;
use crate::dsp::biquad::BiquadLowPass;
use crate::dsp::onset::OnsetDetector;
use crate::ports::{HapticEvent, ImpactLevel};

/// O(1)-per-sample audio-to-haptic processor with low-pass filtering, onset detection,
/// impact classification, and cooldown gating.
#[derive(Debug, Clone, Copy)]
pub struct DspProcessor {
    lowpass: BiquadLowPass,
    onset: OnsetDetector,
    last_trigger_ms: Option<u64>,
}

impl DspProcessor {
    #[must_use]
    pub fn new(sample_rate: f32) -> Self {
        Self {
            lowpass: BiquadLowPass::new(sample_rate, 120.0),
            onset: OnsetDetector::new(sample_rate),
            last_trigger_ms: None,
        }
    }

    pub fn process_block(
        &mut self,
        samples: &[f32],
        params: &DspParams,
        now_ms: u64,
    ) -> Option<HapticEvent> {
        self.lowpass.set_cutoff(params.lowpass_hz);
        let peak_onset = self.update_peak_onset(samples);

        if !params.enabled || peak_onset < params.threshold || self.in_cooldown(now_ms, params) {
            return None;
        }

        self.last_trigger_ms = Some(now_ms);
        Some(classify_event(peak_onset, params))
    }

    pub fn reset(&mut self) {
        self.lowpass.reset();
        self.onset.reset();
        self.last_trigger_ms = None;
    }

    fn update_peak_onset(&mut self, samples: &[f32]) -> f32 {
        let mut peak = 0.0f32;
        for &sample in samples {
            let filtered = self.lowpass.process_sample(sample);
            let value = self.onset.process_sample(filtered);
            if value > peak {
                peak = value;
            }
        }
        peak
    }

    fn in_cooldown(&self, now_ms: u64, params: &DspParams) -> bool {
        let Some(last) = self.last_trigger_ms else {
            return false;
        };
        now_ms.saturating_sub(last) < u64::from(params.cooldown_ms)
    }
}

fn classify_event(peak_onset: f32, params: &DspParams) -> HapticEvent {
    let heavy_threshold = params.threshold * params.heavy_threshold_multiplier;
    let (level, waveform_id) = if peak_onset >= heavy_threshold {
        (ImpactLevel::Heavy, params.heavy_waveform_id)
    } else {
        (ImpactLevel::Light, params.light_waveform_id)
    };
    HapticEvent {
        level,
        waveform_id,
        strength: peak_onset,
    }
}

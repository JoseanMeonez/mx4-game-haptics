pub mod biquad;
mod character;
pub mod onset;

use crate::config::DspParams;
use crate::dsp::biquad::BiquadLowPass;
use crate::dsp::character::{choose_event, BlockFeatures, TailState};
use crate::dsp::onset::OnsetDetector;
use crate::ports::{HapticEvent, ImpactLevel};

/// O(1)-per-sample audio-to-haptic processor with low-pass filtering, onset detection,
/// character classification, sustain tails, and cooldown gating.
#[derive(Debug, Clone, Copy)]
pub struct DspProcessor {
    lowpass: BiquadLowPass,
    onset: OnsetDetector,
    last_trigger_ms: Option<u64>,
    last_sustained_ms: Option<u64>,
    tail: TailState,
}

impl DspProcessor {
    #[must_use]
    pub fn new(sample_rate: f32) -> Self {
        Self {
            lowpass: BiquadLowPass::new(sample_rate, 120.0),
            onset: OnsetDetector::new(sample_rate),
            last_trigger_ms: None,
            last_sustained_ms: None,
            tail: TailState::default(),
        }
    }

    pub fn process_block(
        &mut self,
        samples: &[f32],
        params: &DspParams,
        now_ms: u64,
    ) -> Option<HapticEvent> {
        self.lowpass.set_cutoff(params.lowpass_hz);
        let features = self.measure_block(samples);
        if !params.enabled {
            self.tail.reset();
            return None;
        }
        if features.peak_onset >= params.threshold && !self.in_cooldown(now_ms, params) {
            let event = choose_event(features, params);
            if event.level == ImpactLevel::Sustained && self.sustained_locked(now_ms, params) {
                return None;
            }
            self.last_trigger_ms = Some(now_ms);
            if event.level == ImpactLevel::Sustained {
                self.last_sustained_ms = Some(now_ms);
            }
            self.tail
                .on_trigger(now_ms, event.level, &params.character, features.fast_peak);
            return Some(event);
        }
        if self
            .tail
            .poll(now_ms, features.fast_peak, &params.character)
        {
            return Some(self.tail.event(&params.character, features.fast_peak));
        }
        None
    }

    pub fn reset(&mut self) {
        self.lowpass.reset();
        self.onset.reset();
        self.last_trigger_ms = None;
        self.last_sustained_ms = None;
        self.tail.reset();
    }

    fn sustained_locked(&self, now_ms: u64, params: &DspParams) -> bool {
        let Some(last) = self.last_sustained_ms else {
            return false;
        };
        now_ms.saturating_sub(last) < u64::from(params.character.sustain_lockout_ms)
    }

    fn measure_block(&mut self, samples: &[f32]) -> BlockFeatures {
        let mut features = BlockFeatures::default();
        for &sample in samples {
            let filtered = self.lowpass.process_sample(sample);
            let onset = self.onset.process_sample(filtered);
            features.fast_peak = features.fast_peak.max(self.onset.fast_envelope());
            if onset > features.peak_onset {
                features.peak_onset = onset;
                features.slow_over_fast = self.onset.slow_over_fast();
            }
        }
        features
    }

    fn in_cooldown(&self, now_ms: u64, params: &DspParams) -> bool {
        let Some(last) = self.last_trigger_ms else {
            return false;
        };
        now_ms.saturating_sub(last) < u64::from(params.cooldown_ms)
    }
}

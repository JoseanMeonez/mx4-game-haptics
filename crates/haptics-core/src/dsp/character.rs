use crate::config::{CharacterParams, DspParams};
use crate::ports::{HapticEvent, ImpactLevel};

const MAX_BLOCK_GAP_MS: u32 = 64;

/// Causal per-block features used for zero-lookahead character classification.
#[derive(Debug, Clone, Copy, Default)]
pub struct BlockFeatures {
    pub peak_onset: f32,
    pub slow_over_fast: f32,
    pub fast_peak: f32,
}

pub fn choose_event(features: BlockFeatures, params: &DspParams) -> HapticEvent {
    let (level, waveform_id) = if params.character.enabled {
        choose_character(features, params)
    } else {
        choose_legacy(features.peak_onset, params)
    };
    HapticEvent {
        level,
        waveform_id,
        strength: features.peak_onset,
    }
}

fn choose_character(features: BlockFeatures, params: &DspParams) -> (ImpactLevel, u8) {
    let character = &params.character;
    if features.slow_over_fast >= character.sustain_min_ratio {
        (ImpactLevel::Sustained, character.sustained_waveform_id)
    } else if features.peak_onset < heavy_threshold(params) {
        (ImpactLevel::Light, params.light_waveform_id)
    } else if features.slow_over_fast <= character.sharp_max_ratio {
        (ImpactLevel::Sharp, character.sharp_waveform_id)
    } else {
        (ImpactLevel::Damp, character.damp_waveform_id)
    }
}

fn choose_legacy(peak_onset: f32, params: &DspParams) -> (ImpactLevel, u8) {
    if peak_onset >= heavy_threshold(params) {
        (ImpactLevel::Heavy, params.heavy_waveform_id)
    } else {
        (ImpactLevel::Light, params.light_waveform_id)
    }
}

fn heavy_threshold(params: &DspParams) -> f32 {
    params.threshold * params.heavy_threshold_multiplier
}

/// One-shot sustain extension: after a Sharp/Damp head, fires one Tail event when
/// the fast envelope holds above `tail_sustain_ratio * reference` for `tail_hold_ms`.
#[derive(Debug, Clone, Copy, Default)]
pub struct TailState {
    armed: bool,
    fired: bool,
    reference: f32,
    hold_ms: u32,
    last_block_ms: Option<u64>,
}

impl TailState {
    pub fn on_trigger(
        &mut self,
        now_ms: u64,
        level: ImpactLevel,
        character: &CharacterParams,
        fast_peak: f32,
    ) {
        self.armed = character.enabled && matches!(level, ImpactLevel::Sharp | ImpactLevel::Damp);
        self.fired = false;
        self.hold_ms = 0;
        self.reference = fast_peak;
        self.last_block_ms = Some(now_ms);
    }

    pub fn poll(&mut self, now_ms: u64, fast_peak: f32, character: &CharacterParams) -> bool {
        let dt = self.last_block_ms.map_or(0, |last| {
            now_ms.saturating_sub(last).min(u64::from(MAX_BLOCK_GAP_MS)) as u32
        });
        self.last_block_ms = Some(now_ms);
        if !self.armed || self.fired {
            return false;
        }
        self.reference = self.reference.max(fast_peak);
        if self.reference <= f32::EPSILON
            || fast_peak < self.reference * character.tail_sustain_ratio
        {
            self.hold_ms = 0;
            return false;
        }
        self.hold_ms = self.hold_ms.saturating_add(dt);
        if self.hold_ms >= character.tail_hold_ms {
            self.fired = true;
            return true;
        }
        false
    }

    pub fn event(&self, character: &CharacterParams, strength: f32) -> HapticEvent {
        HapticEvent {
            level: ImpactLevel::Tail,
            waveform_id: character.sustained_waveform_id,
            strength,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

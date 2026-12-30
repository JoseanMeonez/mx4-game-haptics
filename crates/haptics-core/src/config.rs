use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};

use crate::ports::AudioTarget;

pub const MIN_LOWPASS_HZ: f32 = 30.0;
pub const MAX_LOWPASS_HZ: f32 = 160.0;
pub const DEFAULT_LOWPASS_HZ: f32 = 130.0;
pub const MIN_THRESHOLD: f32 = 0.001;
pub const MAX_THRESHOLD: f32 = 1.0;
pub const DEFAULT_THRESHOLD: f32 = 0.03;
pub const MIN_HEAVY_MULTIPLIER: f32 = 1.0;
pub const MAX_HEAVY_MULTIPLIER: f32 = 10.0;
pub const DEFAULT_HEAVY_MULTIPLIER: f32 = 1.75;
pub const MIN_COOLDOWN_MS: u32 = 16;
pub const MAX_COOLDOWN_MS: u32 = 500;
pub const DEFAULT_COOLDOWN_MS: u32 = 40;
pub const DEFAULT_INTENSITY: u8 = 80;
pub const DEFAULT_LIGHT_WAVEFORM_ID: u8 = 4;
pub const DEFAULT_HEAVY_WAVEFORM_ID: u8 = 1;
pub const DEFAULT_SHARP_WAVEFORM_ID: u8 = 2;
pub const DEFAULT_DAMP_WAVEFORM_ID: u8 = 3;
pub const DEFAULT_SUSTAINED_WAVEFORM_ID: u8 = 9;
pub const DEFAULT_SHARP_MAX_RATIO: f32 = 0.30;
pub const DEFAULT_SUSTAIN_MIN_RATIO: f32 = 0.45;
pub const DEFAULT_TAIL_SUSTAIN_RATIO: f32 = 0.60;
pub const MIN_TAIL_HOLD_MS: u32 = 5;
pub const MAX_TAIL_HOLD_MS: u32 = 250;
pub const DEFAULT_TAIL_HOLD_MS: u32 = 35;
pub const MAX_SUSTAIN_LOCKOUT_MS: u32 = 2_000;
pub const DEFAULT_SUSTAIN_LOCKOUT_MS: u32 = 300;

/// Causal character-classification parameters: waveform IDs per attack class and
/// thresholds over the slow/fast envelope ratio (0 = sudden, 1 = fully sustained).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CharacterParams {
    pub enabled: bool,
    pub sharp_waveform_id: u8,
    pub damp_waveform_id: u8,
    pub sustained_waveform_id: u8,
    pub sharp_max_ratio: f32,
    pub sustain_min_ratio: f32,
    pub tail_sustain_ratio: f32,
    pub tail_hold_ms: u32,
    pub sustain_lockout_ms: u32,
}

impl Default for CharacterParams {
    fn default() -> Self {
        Self {
            enabled: false,
            sharp_waveform_id: DEFAULT_SHARP_WAVEFORM_ID,
            damp_waveform_id: DEFAULT_DAMP_WAVEFORM_ID,
            sustained_waveform_id: DEFAULT_SUSTAINED_WAVEFORM_ID,
            sharp_max_ratio: DEFAULT_SHARP_MAX_RATIO,
            sustain_min_ratio: DEFAULT_SUSTAIN_MIN_RATIO,
            tail_sustain_ratio: DEFAULT_TAIL_SUSTAIN_RATIO,
            tail_hold_ms: DEFAULT_TAIL_HOLD_MS,
            sustain_lockout_ms: DEFAULT_SUSTAIN_LOCKOUT_MS,
        }
    }
}

impl CharacterParams {
    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            enabled: self.enabled,
            sharp_waveform_id: self.sharp_waveform_id,
            damp_waveform_id: self.damp_waveform_id,
            sustained_waveform_id: self.sustained_waveform_id,
            sharp_max_ratio: clamp_finite(self.sharp_max_ratio, 0.0, 1.0, DEFAULT_SHARP_MAX_RATIO),
            sustain_min_ratio: clamp_finite(
                self.sustain_min_ratio,
                0.0,
                1.0,
                DEFAULT_SUSTAIN_MIN_RATIO,
            ),
            tail_sustain_ratio: clamp_finite(
                self.tail_sustain_ratio,
                0.0,
                1.0,
                DEFAULT_TAIL_SUSTAIN_RATIO,
            ),
            tail_hold_ms: self.tail_hold_ms.clamp(MIN_TAIL_HOLD_MS, MAX_TAIL_HOLD_MS),
            sustain_lockout_ms: self.sustain_lockout_ms.min(MAX_SUSTAIN_LOCKOUT_MS),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DspParams {
    pub enabled: bool,
    pub lowpass_hz: f32,
    pub threshold: f32,
    pub heavy_threshold_multiplier: f32,
    pub cooldown_ms: u32,
    pub intensity: u8,
    pub light_waveform_id: u8,
    pub heavy_waveform_id: u8,
    pub character: CharacterParams,
}

impl Default for DspParams {
    fn default() -> Self {
        Self {
            enabled: true,
            lowpass_hz: DEFAULT_LOWPASS_HZ,
            threshold: DEFAULT_THRESHOLD,
            heavy_threshold_multiplier: DEFAULT_HEAVY_MULTIPLIER,
            cooldown_ms: DEFAULT_COOLDOWN_MS,
            intensity: DEFAULT_INTENSITY,
            light_waveform_id: DEFAULT_LIGHT_WAVEFORM_ID,
            heavy_waveform_id: DEFAULT_HEAVY_WAVEFORM_ID,
            character: CharacterParams::default(),
        }
    }
}

impl DspParams {
    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            enabled: self.enabled,
            lowpass_hz: clamp_finite(
                self.lowpass_hz,
                MIN_LOWPASS_HZ,
                MAX_LOWPASS_HZ,
                DEFAULT_LOWPASS_HZ,
            ),
            threshold: clamp_finite(
                self.threshold,
                MIN_THRESHOLD,
                MAX_THRESHOLD,
                DEFAULT_THRESHOLD,
            ),
            heavy_threshold_multiplier: clamp_finite(
                self.heavy_threshold_multiplier,
                MIN_HEAVY_MULTIPLIER,
                MAX_HEAVY_MULTIPLIER,
                DEFAULT_HEAVY_MULTIPLIER,
            ),
            cooldown_ms: self.cooldown_ms.clamp(MIN_COOLDOWN_MS, MAX_COOLDOWN_MS),
            intensity: self.intensity.min(100),
            light_waveform_id: self.light_waveform_id,
            heavy_waveform_id: self.heavy_waveform_id,
            character: self.character.clamped(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HapticProfile {
    pub name: String,
    pub match_executables: Vec<String>,
    pub dsp: DspParams,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileMode {
    Auto,
    Manual,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProfileCollection {
    pub active_mode: ProfileMode,
    pub selected_profile: String,
    pub audio_target: AudioTarget,
    pub profiles: Vec<HapticProfile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigChange {
    pub hardware_config_changed: bool,
}

pub struct AtomicConfig {
    enabled: AtomicBool,
    lowpass_bits: AtomicU32,
    threshold_bits: AtomicU32,
    heavy_mult_bits: AtomicU32,
    cooldown_ms: AtomicU32,
    intensity: AtomicU8,
    light_waveform_id: AtomicU8,
    heavy_waveform_id: AtomicU8,
    character: AtomicCharacter,
}

impl AtomicConfig {
    #[must_use]
    pub fn new(params: DspParams) -> Self {
        let p = params.clamped();
        Self {
            enabled: AtomicBool::new(p.enabled),
            lowpass_bits: AtomicU32::new(p.lowpass_hz.to_bits()),
            threshold_bits: AtomicU32::new(p.threshold.to_bits()),
            heavy_mult_bits: AtomicU32::new(p.heavy_threshold_multiplier.to_bits()),
            cooldown_ms: AtomicU32::new(p.cooldown_ms),
            intensity: AtomicU8::new(p.intensity),
            light_waveform_id: AtomicU8::new(p.light_waveform_id),
            heavy_waveform_id: AtomicU8::new(p.heavy_waveform_id),
            character: AtomicCharacter::new(p.character),
        }
    }

    /// Applies `params` using `Relaxed` atomics; assumes a single control-plane writer so
    /// `hardware_config_changed` detection stays race-free.
    pub fn update(&self, params: DspParams) -> ConfigChange {
        let p = params.clamped();
        let prev_enabled = self.enabled.swap(p.enabled, Ordering::Relaxed);
        self.lowpass_bits
            .store(p.lowpass_hz.to_bits(), Ordering::Relaxed);
        self.threshold_bits
            .store(p.threshold.to_bits(), Ordering::Relaxed);
        self.heavy_mult_bits
            .store(p.heavy_threshold_multiplier.to_bits(), Ordering::Relaxed);
        self.cooldown_ms.store(p.cooldown_ms, Ordering::Relaxed);
        let prev_intensity = self.intensity.swap(p.intensity, Ordering::Relaxed);
        self.light_waveform_id
            .store(p.light_waveform_id, Ordering::Relaxed);
        self.heavy_waveform_id
            .store(p.heavy_waveform_id, Ordering::Relaxed);
        self.character.update(p.character);

        ConfigChange {
            hardware_config_changed: prev_enabled != p.enabled || prev_intensity != p.intensity,
        }
    }

    #[must_use]
    pub fn snapshot(&self) -> DspParams {
        DspParams {
            enabled: self.enabled.load(Ordering::Relaxed),
            lowpass_hz: f32::from_bits(self.lowpass_bits.load(Ordering::Relaxed)),
            threshold: f32::from_bits(self.threshold_bits.load(Ordering::Relaxed)),
            heavy_threshold_multiplier: f32::from_bits(
                self.heavy_mult_bits.load(Ordering::Relaxed),
            ),
            cooldown_ms: self.cooldown_ms.load(Ordering::Relaxed),
            intensity: self.intensity.load(Ordering::Relaxed),
            light_waveform_id: self.light_waveform_id.load(Ordering::Relaxed),
            heavy_waveform_id: self.heavy_waveform_id.load(Ordering::Relaxed),
            character: self.character.snapshot(),
        }
    }
}

struct AtomicCharacter {
    enabled: AtomicBool,
    sharp_waveform_id: AtomicU8,
    damp_waveform_id: AtomicU8,
    sustained_waveform_id: AtomicU8,
    sharp_max_ratio_bits: AtomicU32,
    sustain_min_ratio_bits: AtomicU32,
    tail_sustain_ratio_bits: AtomicU32,
    tail_hold_ms: AtomicU32,
    sustain_lockout_ms: AtomicU32,
}

impl AtomicCharacter {
    fn new(c: CharacterParams) -> Self {
        Self {
            enabled: AtomicBool::new(c.enabled),
            sharp_waveform_id: AtomicU8::new(c.sharp_waveform_id),
            damp_waveform_id: AtomicU8::new(c.damp_waveform_id),
            sustained_waveform_id: AtomicU8::new(c.sustained_waveform_id),
            sharp_max_ratio_bits: AtomicU32::new(c.sharp_max_ratio.to_bits()),
            sustain_min_ratio_bits: AtomicU32::new(c.sustain_min_ratio.to_bits()),
            tail_sustain_ratio_bits: AtomicU32::new(c.tail_sustain_ratio.to_bits()),
            tail_hold_ms: AtomicU32::new(c.tail_hold_ms),
            sustain_lockout_ms: AtomicU32::new(c.sustain_lockout_ms),
        }
    }

    fn update(&self, c: CharacterParams) {
        let c = c.clamped();
        self.enabled.store(c.enabled, Ordering::Relaxed);
        self.sharp_waveform_id
            .store(c.sharp_waveform_id, Ordering::Relaxed);
        self.damp_waveform_id
            .store(c.damp_waveform_id, Ordering::Relaxed);
        self.sustained_waveform_id
            .store(c.sustained_waveform_id, Ordering::Relaxed);
        self.sharp_max_ratio_bits
            .store(c.sharp_max_ratio.to_bits(), Ordering::Relaxed);
        self.sustain_min_ratio_bits
            .store(c.sustain_min_ratio.to_bits(), Ordering::Relaxed);
        self.tail_sustain_ratio_bits
            .store(c.tail_sustain_ratio.to_bits(), Ordering::Relaxed);
        self.tail_hold_ms.store(c.tail_hold_ms, Ordering::Relaxed);
        self.sustain_lockout_ms
            .store(c.sustain_lockout_ms, Ordering::Relaxed);
    }

    fn snapshot(&self) -> CharacterParams {
        CharacterParams {
            enabled: self.enabled.load(Ordering::Relaxed),
            sharp_waveform_id: self.sharp_waveform_id.load(Ordering::Relaxed),
            damp_waveform_id: self.damp_waveform_id.load(Ordering::Relaxed),
            sustained_waveform_id: self.sustained_waveform_id.load(Ordering::Relaxed),
            sharp_max_ratio: f32::from_bits(self.sharp_max_ratio_bits.load(Ordering::Relaxed)),
            sustain_min_ratio: f32::from_bits(self.sustain_min_ratio_bits.load(Ordering::Relaxed)),
            tail_sustain_ratio: f32::from_bits(
                self.tail_sustain_ratio_bits.load(Ordering::Relaxed),
            ),
            tail_hold_ms: self.tail_hold_ms.load(Ordering::Relaxed),
            sustain_lockout_ms: self.sustain_lockout_ms.load(Ordering::Relaxed),
        }
    }
}

fn clamp_finite(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

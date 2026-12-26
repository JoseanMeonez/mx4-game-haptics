use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};

use crate::ports::AudioTarget;

pub const MIN_LOWPASS_HZ: f32 = 30.0;
pub const MAX_LOWPASS_HZ: f32 = 160.0;
pub const DEFAULT_LOWPASS_HZ: f32 = 130.0;
pub const MIN_THRESHOLD: f32 = 0.001;
pub const MAX_THRESHOLD: f32 = 1.0;
pub const DEFAULT_THRESHOLD: f32 = 0.02;
pub const MIN_HEAVY_MULTIPLIER: f32 = 1.0;
pub const MAX_HEAVY_MULTIPLIER: f32 = 10.0;
pub const DEFAULT_HEAVY_MULTIPLIER: f32 = 1.75;
pub const MIN_COOLDOWN_MS: u32 = 16;
pub const MAX_COOLDOWN_MS: u32 = 500;
pub const DEFAULT_COOLDOWN_MS: u32 = 40;
pub const DEFAULT_INTENSITY: u8 = 80;
pub const DEFAULT_LIGHT_WAVEFORM_ID: u8 = 4;
pub const DEFAULT_HEAVY_WAVEFORM_ID: u8 = 1;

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

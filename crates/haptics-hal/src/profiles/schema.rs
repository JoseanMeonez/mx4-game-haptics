use std::collections::BTreeMap;

use haptics_core::config::{DspParams, HapticProfile, ProfileCollection, ProfileMode};
use haptics_core::ports::{AudioTarget, HapticError};
use haptics_core::profiles::DEFAULT_PROFILE_NAME;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ProfileModeDto {
    #[default]
    Auto,
    Manual,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum AudioTargetDto {
    #[default]
    System,
    Process {
        executable: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct ProfileEntryDto {
    enabled: bool,
    match_executables: Vec<String>,
    lowpass_hz: f32,
    threshold: f32,
    heavy_threshold_multiplier: f32,
    cooldown_ms: u32,
    intensity: u8,
    light_waveform_id: u8,
    heavy_waveform_id: u8,
}

impl Default for ProfileEntryDto {
    fn default() -> Self {
        let d = DspParams::default();
        Self {
            enabled: d.enabled,
            match_executables: Vec::new(),
            lowpass_hz: d.lowpass_hz,
            threshold: d.threshold,
            heavy_threshold_multiplier: d.heavy_threshold_multiplier,
            cooldown_ms: d.cooldown_ms,
            intensity: d.intensity,
            light_waveform_id: d.light_waveform_id,
            heavy_waveform_id: d.heavy_waveform_id,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct ProfilesFileDto {
    active_mode: ProfileModeDto,
    selected_profile: String,
    audio_target: AudioTargetDto,
    profiles: BTreeMap<String, ProfileEntryDto>,
}

impl Default for ProfilesFileDto {
    fn default() -> Self {
        Self {
            active_mode: ProfileModeDto::Auto,
            selected_profile: DEFAULT_PROFILE_NAME.to_owned(),
            audio_target: AudioTargetDto::System,
            profiles: BTreeMap::new(),
        }
    }
}

pub fn parse_profiles_toml(raw: &str) -> Result<ProfileCollection, HapticError> {
    let dto: ProfilesFileDto =
        toml::from_str(raw).map_err(|err| HapticError::Storage(err.to_string()))?;
    let mut profiles = Vec::with_capacity(dto.profiles.len());
    for (name, entry) in dto.profiles {
        if name.trim().is_empty() {
            return Err(HapticError::Storage(
                "profile key must not be empty".to_owned(),
            ));
        }
        profiles.push(entry_to_domain(name, entry));
    }
    let mut collection = ProfileCollection {
        active_mode: mode_to_domain(dto.active_mode),
        selected_profile: dto.selected_profile,
        audio_target: target_to_domain(dto.audio_target),
        profiles,
    };
    collection.ensure_default();
    Ok(collection)
}

pub fn serialize_profiles_toml(collection: &ProfileCollection) -> Result<String, HapticError> {
    let mut normalized = collection.clone();
    normalized.ensure_default();
    let mut profiles = BTreeMap::new();
    for profile in normalized.profiles {
        let name = profile.name.clone();
        profiles.insert(name, domain_to_entry(profile));
    }
    let dto = ProfilesFileDto {
        active_mode: domain_to_mode(normalized.active_mode),
        selected_profile: normalized.selected_profile,
        audio_target: domain_to_target(normalized.audio_target),
        profiles,
    };
    toml::to_string_pretty(&dto).map_err(|err| HapticError::Storage(err.to_string()))
}

fn entry_to_domain(name: String, e: ProfileEntryDto) -> HapticProfile {
    HapticProfile {
        name,
        match_executables: e.match_executables,
        dsp: DspParams {
            enabled: e.enabled,
            lowpass_hz: e.lowpass_hz,
            threshold: e.threshold,
            heavy_threshold_multiplier: e.heavy_threshold_multiplier,
            cooldown_ms: e.cooldown_ms,
            intensity: e.intensity,
            light_waveform_id: e.light_waveform_id,
            heavy_waveform_id: e.heavy_waveform_id,
        }
        .clamped(),
    }
}

fn domain_to_entry(profile: HapticProfile) -> ProfileEntryDto {
    let d = profile.dsp.clamped();
    ProfileEntryDto {
        enabled: d.enabled,
        match_executables: profile.match_executables,
        lowpass_hz: d.lowpass_hz,
        threshold: d.threshold,
        heavy_threshold_multiplier: d.heavy_threshold_multiplier,
        cooldown_ms: d.cooldown_ms,
        intensity: d.intensity,
        light_waveform_id: d.light_waveform_id,
        heavy_waveform_id: d.heavy_waveform_id,
    }
}

fn mode_to_domain(mode: ProfileModeDto) -> ProfileMode {
    match mode {
        ProfileModeDto::Auto => ProfileMode::Auto,
        ProfileModeDto::Manual => ProfileMode::Manual,
    }
}

fn domain_to_mode(mode: ProfileMode) -> ProfileModeDto {
    match mode {
        ProfileMode::Auto => ProfileModeDto::Auto,
        ProfileMode::Manual => ProfileModeDto::Manual,
    }
}

fn target_to_domain(target: AudioTargetDto) -> AudioTarget {
    match target {
        AudioTargetDto::System => AudioTarget::SystemOutput,
        AudioTargetDto::Process { executable } => AudioTarget::Process { executable },
    }
}

fn domain_to_target(target: AudioTarget) -> AudioTargetDto {
    match target {
        AudioTarget::SystemOutput => AudioTargetDto::System,
        AudioTarget::Process { executable } => AudioTargetDto::Process { executable },
    }
}

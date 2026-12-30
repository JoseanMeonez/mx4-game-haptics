use haptics_core::config::{
    CharacterParams, DspParams, HapticProfile, ProfileCollection, ProfileMode,
};
use haptics_core::ports::{AudioTarget, ConnectionState, TransportKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileModeDto {
    Auto,
    Manual,
}

impl From<ProfileMode> for ProfileModeDto {
    fn from(mode: ProfileMode) -> Self {
        match mode {
            ProfileMode::Auto => Self::Auto,
            ProfileMode::Manual => Self::Manual,
        }
    }
}

impl From<ProfileModeDto> for ProfileMode {
    fn from(mode: ProfileModeDto) -> Self {
        match mode {
            ProfileModeDto::Auto => Self::Auto,
            ProfileModeDto::Manual => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AudioTargetDto {
    System,
    Process { executable: String },
}

impl From<&AudioTarget> for AudioTargetDto {
    fn from(target: &AudioTarget) -> Self {
        match target {
            AudioTarget::SystemOutput => Self::System,
            AudioTarget::Process { executable } => Self::Process {
                executable: executable.clone(),
            },
        }
    }
}

impl TryFrom<AudioTargetDto> for AudioTarget {
    type Error = String;

    fn try_from(dto: AudioTargetDto) -> Result<Self, Self::Error> {
        match dto {
            AudioTargetDto::System => Ok(Self::SystemOutput),
            AudioTargetDto::Process { executable } => {
                let trimmed = executable.trim();
                if trimmed.is_empty() {
                    return Err("process executable must not be empty".to_owned());
                }
                Ok(Self::Process {
                    executable: trimmed.to_owned(),
                })
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LiveParamsDto {
    pub enabled: bool,
    pub lowpass_hz: f32,
    pub threshold: f32,
    pub heavy_threshold_multiplier: f32,
    pub cooldown_ms: u32,
    pub intensity: u8,
    pub light_waveform_id: u8,
    pub heavy_waveform_id: u8,
    pub character_enabled: bool,
    pub sharp_waveform_id: u8,
    pub damp_waveform_id: u8,
    pub sustained_waveform_id: u8,
    pub sharp_max_ratio: f32,
    pub sustain_min_ratio: f32,
    pub tail_sustain_ratio: f32,
    pub tail_hold_ms: u32,
    pub sustain_lockout_ms: u32,
}

impl Default for LiveParamsDto {
    fn default() -> Self {
        Self::from(DspParams::default())
    }
}

impl From<DspParams> for LiveParamsDto {
    fn from(p: DspParams) -> Self {
        let c = p.character;
        Self {
            enabled: p.enabled,
            lowpass_hz: p.lowpass_hz,
            threshold: p.threshold,
            heavy_threshold_multiplier: p.heavy_threshold_multiplier,
            cooldown_ms: p.cooldown_ms,
            intensity: p.intensity,
            light_waveform_id: p.light_waveform_id,
            heavy_waveform_id: p.heavy_waveform_id,
            character_enabled: c.enabled,
            sharp_waveform_id: c.sharp_waveform_id,
            damp_waveform_id: c.damp_waveform_id,
            sustained_waveform_id: c.sustained_waveform_id,
            sharp_max_ratio: c.sharp_max_ratio,
            sustain_min_ratio: c.sustain_min_ratio,
            tail_sustain_ratio: c.tail_sustain_ratio,
            tail_hold_ms: c.tail_hold_ms,
            sustain_lockout_ms: c.sustain_lockout_ms,
        }
    }
}

impl LiveParamsDto {
    #[must_use]
    pub fn to_domain(self) -> DspParams {
        DspParams {
            enabled: self.enabled,
            lowpass_hz: self.lowpass_hz,
            threshold: self.threshold,
            heavy_threshold_multiplier: self.heavy_threshold_multiplier,
            cooldown_ms: self.cooldown_ms,
            intensity: self.intensity,
            light_waveform_id: self.light_waveform_id,
            heavy_waveform_id: self.heavy_waveform_id,
            character: CharacterParams {
                enabled: self.character_enabled,
                sharp_waveform_id: self.sharp_waveform_id,
                damp_waveform_id: self.damp_waveform_id,
                sustained_waveform_id: self.sustained_waveform_id,
                sharp_max_ratio: self.sharp_max_ratio,
                sustain_min_ratio: self.sustain_min_ratio,
                tail_sustain_ratio: self.tail_sustain_ratio,
                tail_hold_ms: self.tail_hold_ms,
                sustain_lockout_ms: self.sustain_lockout_ms,
            },
        }
        .clamped()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileDto {
    pub name: String,
    pub match_executables: Vec<String>,
    pub dsp: LiveParamsDto,
}

impl From<&HapticProfile> for ProfileDto {
    fn from(profile: &HapticProfile) -> Self {
        Self {
            name: profile.name.clone(),
            match_executables: profile.match_executables.clone(),
            dsp: LiveParamsDto::from(profile.dsp),
        }
    }
}

impl ProfileDto {
    #[must_use]
    pub fn to_domain(self) -> HapticProfile {
        HapticProfile {
            name: self.name,
            match_executables: self.match_executables,
            dsp: self.dsp.to_domain(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfilesSnapshotDto {
    pub active_mode: ProfileModeDto,
    pub selected_profile: String,
    pub profiles: Vec<ProfileDto>,
}

impl From<&ProfileCollection> for ProfilesSnapshotDto {
    fn from(col: &ProfileCollection) -> Self {
        Self {
            active_mode: ProfileModeDto::from(col.active_mode),
            selected_profile: col.selected_profile.clone(),
            profiles: col.profiles.iter().map(ProfileDto::from).collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioTargetsDto {
    pub process_selection_supported: bool,
    pub active_target: AudioTargetDto,
    pub processes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatusSnapshot {
    pub connected: bool,
    pub transport: Option<String>,
    pub waveforms: Vec<u8>,
    pub audio_target: AudioTargetDto,
    pub active_profile: String,
    pub active_mode: ProfileModeDto,
    pub foreground_app: Option<String>,
    pub permission_warning: Option<String>,
    pub live_params: LiveParamsDto,
}

#[must_use]
pub fn format_connection(state: ConnectionState) -> (bool, Option<String>) {
    match state {
        ConnectionState::Disconnected => (false, None),
        ConnectionState::Connected(TransportKind::LogiBolt) => (true, Some("Logi Bolt".to_owned())),
        ConnectionState::Connected(TransportKind::BluetoothLe) => {
            (true, Some("Bluetooth LE".to_owned()))
        }
    }
}

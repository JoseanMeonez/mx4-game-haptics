use crate::config::{AtomicConfig, DspParams, HapticProfile, ProfileCollection, ProfileMode};
use crate::ports::{ActiveAppDetector, AudioTarget, HapticError};

pub const DEFAULT_PROFILE_NAME: &str = "default";

static FALLBACK_DEFAULT: std::sync::LazyLock<HapticProfile> =
    std::sync::LazyLock::new(HapticProfile::default);

impl Default for HapticProfile {
    fn default() -> Self {
        Self {
            name: DEFAULT_PROFILE_NAME.to_owned(),
            match_executables: Vec::new(),
            dsp: DspParams::default(),
        }
    }
}

impl Default for ProfileCollection {
    fn default() -> Self {
        Self {
            active_mode: ProfileMode::Auto,
            selected_profile: DEFAULT_PROFILE_NAME.to_owned(),
            audio_target: AudioTarget::SystemOutput,
            profiles: vec![HapticProfile::default()],
        }
    }
}

/// Extracts the lowercased executable basename from Windows or POSIX paths.
#[must_use]
pub fn normalize_executable_name(raw: &str) -> String {
    raw.trim()
        .split(['/', '\\'])
        .rfind(|segment| !segment.is_empty())
        .map(str::to_lowercase)
        .unwrap_or_default()
}

/// Returns `true` when `pattern` and `foreground` normalize to the same non-empty basename.
#[must_use]
pub fn executable_matches(pattern: &str, foreground: &str) -> bool {
    let norm_pattern = normalize_executable_name(pattern);
    let norm_fg = normalize_executable_name(foreground);
    !norm_pattern.is_empty() && norm_pattern == norm_fg
}

impl ProfileCollection {
    /// Ensures a `"default"` profile exists, clamps DSP parameters, and fixes dangling selection.
    pub fn ensure_default(&mut self) {
        self.normalize_profiles();
        if self.find_profile(DEFAULT_PROFILE_NAME).is_none() {
            self.profiles.insert(0, HapticProfile::default());
        }
        for profile in &mut self.profiles {
            profile.dsp = profile.dsp.clamped();
        }
        let selected = self.selected_profile.trim().to_owned();
        if self.find_profile(&selected).is_some() {
            self.selected_profile = selected;
        } else {
            self.selected_profile = DEFAULT_PROFILE_NAME.to_owned();
        }
    }

    fn normalize_profiles(&mut self) {
        let mut normalized: Vec<HapticProfile> = Vec::with_capacity(self.profiles.len());
        for mut profile in self.profiles.drain(..) {
            let name = profile.name.trim().to_owned();
            if name.is_empty() {
                continue;
            }
            if normalized.iter().any(|existing| existing.name == name) {
                continue;
            }
            profile.name = name;
            normalized.push(profile);
        }
        self.profiles = normalized;
    }

    #[must_use]
    pub fn find_profile(&self, name: &str) -> Option<&HapticProfile> {
        self.profiles.iter().find(|p| p.name == name)
    }

    #[must_use]
    pub fn resolve_active(&self, foreground_exe: Option<&str>) -> &HapticProfile {
        if self.active_mode == ProfileMode::Auto {
            if let Some(fg) = foreground_exe {
                if let Some(matched) = self.match_foreground(fg) {
                    return matched;
                }
            }
        }
        self.fallback_profile()
    }

    pub fn upsert_profile(&mut self, mut profile: HapticProfile) -> Result<(), HapticError> {
        let name = profile.name.trim().to_owned();
        if name.is_empty() {
            return Err(HapticError::Storage(
                "profile name must not be empty".to_owned(),
            ));
        }
        profile.name = name;
        profile.dsp = profile.dsp.clamped();
        if let Some(existing) = self.profiles.iter_mut().find(|p| p.name == profile.name) {
            *existing = profile;
        } else {
            self.profiles.push(profile);
        }
        self.ensure_default();
        Ok(())
    }

    pub fn delete_profile(&mut self, name: &str) -> Result<(), HapticError> {
        if name == DEFAULT_PROFILE_NAME {
            return Err(HapticError::Storage(
                "cannot delete the default profile".to_owned(),
            ));
        }
        let Some(pos) = self.profiles.iter().position(|p| p.name == name) else {
            return Err(HapticError::Storage(format!("profile not found: {name}")));
        };
        self.profiles.remove(pos);
        if self.selected_profile == name {
            self.selected_profile = DEFAULT_PROFILE_NAME.to_owned();
        }
        Ok(())
    }

    pub fn set_mode(
        &mut self,
        mode: ProfileMode,
        selected: Option<&str>,
    ) -> Result<(), HapticError> {
        if let Some(name) = selected {
            if self.find_profile(name).is_none() {
                return Err(HapticError::Storage(format!("profile not found: {name}")));
            }
            self.selected_profile = name.to_owned();
        }
        self.active_mode = mode;
        Ok(())
    }

    fn match_foreground(&self, foreground: &str) -> Option<&HapticProfile> {
        if normalize_executable_name(foreground).is_empty() {
            return None;
        }
        self.profiles.iter().find(|profile| {
            profile
                .match_executables
                .iter()
                .any(|pattern| executable_matches(pattern, foreground))
        })
    }

    fn fallback_profile(&self) -> &HapticProfile {
        self.find_profile(&self.selected_profile)
            .or_else(|| self.find_profile(DEFAULT_PROFILE_NAME))
            .or_else(|| self.profiles.first())
            .unwrap_or(&FALLBACK_DEFAULT)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProfileSwitchEvent {
    pub profile_name: String,
    pub params: DspParams,
    pub hardware_config_changed: bool,
}

/// Applies active profile changes to `AtomicConfig` and avoids polling the OS in manual mode.
#[derive(Debug, Default)]
pub struct ProfileSwitcher {
    active_profile: Option<String>,
    last_params: Option<DspParams>,
}

impl ProfileSwitcher {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn active_profile(&self) -> Option<&str> {
        self.active_profile.as_deref()
    }

    /// Aligns switcher memory with an externally applied profile and live parameters.
    pub fn sync_external(&mut self, profile_name: String, params: DspParams) {
        self.active_profile = Some(profile_name);
        self.last_params = Some(params.clamped());
    }

    pub fn tick(
        &mut self,
        collection: &ProfileCollection,
        detector: &dyn ActiveAppDetector,
        config: &AtomicConfig,
    ) -> Option<ProfileSwitchEvent> {
        let fg = if collection.active_mode == ProfileMode::Auto {
            detector.foreground_executable()
        } else {
            None
        };
        let profile = collection.resolve_active(fg.as_deref());
        let clamped = profile.dsp.clamped();
        if self.active_profile.as_deref() == Some(profile.name.as_str())
            && self.last_params == Some(clamped)
        {
            return None;
        }
        let change = config.update(clamped);
        self.active_profile = Some(profile.name.clone());
        self.last_params = Some(clamped);
        Some(ProfileSwitchEvent {
            profile_name: profile.name.clone(),
            params: clamped,
            hardware_config_changed: change.hardware_config_changed,
        })
    }
}

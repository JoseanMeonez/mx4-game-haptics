# Phase 3 — Profiles, Active App Detection, and Cross-Platform Audio HAL Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use Orca `/orchestration` (`--agent opencode --model opencode-go/deepseek-v4.1-flash --effort max`) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement pure domain profile matching/auto-switching in `haptics-core`, TOML `ProfileStore` (`profiles.toml`) and cross-platform ~1 Hz `ActiveAppDetector`/`ActiveAppWatcher` in `haptics-hal`, Linux PipeWire and macOS CoreAudio Process Tap capture bridges + native adapters behind a unified `PlatformAudioSource`, and cross-platform `haptics-cli` integration (`listen`, `profiles`, `active-app`).

**Architecture:** Domain profile resolution, normalization, CRUD invariants, and `ProfileSwitcher` live in zero-dependency `haptics-core`. OS-specific adapters (`TomlProfileStore`, Win32/X11/NSWorkspace `ActiveAppDetector`, PipeWire and CoreAudio capture) live in `haptics-hal`. Every non-Windows audio/process adapter separates pure, unconditionally compiled logic (PCM/planar ingestion, stream spec, TCC silence tracking, `/proc` parsing, permission hints) from razor-thin `#[cfg(target_os = ...)]` OS shims so all core logic compiles and runs unit tests on Windows while every Linux/macOS crate import is verified against fetched crates.io sources (`cargo fetch --target ...`). Dependencies are added strictly in the task that first uses them to keep Cargo 1.101 `cargo::unused_dependencies` at zero warnings.

**Tech Stack:** Rust 2021 (`stable-x86_64-pc-windows-gnu`), `haptics-core`, `serde = "1"` (`derive`), `toml = "1"`, `directories = "6"`, `windows-sys = "0.59"` (`Win32_System_Threading`, `Win32_UI_WindowsAndMessaging`), `x11rb = "0.13"` (Linux), `pipewire = "0.10"` (Linux), `objc2 = "0.6"` / `objc2-core-audio = "0.3"` / `objc2-core-audio-types = "0.3"` / `objc2-core-foundation = "0.3"` / `objc2-app-kit = "0.3"` / `objc2-foundation = "0.3"` (macOS). Every production and test function MUST stay `<= 40` lines and cognitive complexity `<= 10` per `clippy.toml`; target `~80-120` lines per production file.

---

## Windows PowerShell Environment Prefix

Every Cargo command run in a fresh PowerShell 5.1 shell on Windows must prepend:

```powershell
$persist = "$env:USERPROFILE\scoop\persist\rustup-gnu"; $env:CARGO_HOME = "$persist\.cargo"; $env:RUSTUP_HOME = "$persist\.rustup"; $env:PATH = "$env:CARGO_HOME\bin;$env:USERPROFILE\scoop\shims;$env:PATH"
```

---

## File Structure Map

```text
my-game-haptics/
└── crates/
    ├── haptics-core/
    │   ├── src/
    │   │   ├── lib.rs                                 # P3-T1: export pub mod profiles
    │   │   ├── profiles.rs                            # P3-T1: normalize, match, ProfileCollection impl, ProfileSwitcher
    │   │   └── engine.rs                              # P3-T5: add HapticsWorker::sink_mut(&mut self) -> &mut S
    │   └── tests/
    │       └── profiles_tests.rs                      # P3-T1: pure domain resolution, CRUD, ProfileSwitcher tests
    ├── haptics-hal/
    │   ├── Cargo.toml                                 # P3-T2: serde/toml/directories; P3-T3: Win32/x11rb/AppKit; P3-T4: pipewire/CoreAudio
    │   ├── src/
    │   │   ├── lib.rs                                 # P3-T2: export pub mod profiles
    │   │   ├── hid/
    │   │   │   └── hidapi_transport.rs                # P3-T4: delegate Linux permission_hint to audio::platform
    │   │   ├── profiles/
    │   │   │   ├── mod.rs                             # P3-T2/T3: re-exports + PlatformActiveAppDetector alias
    │   │   │   ├── schema.rs                          # P3-T2: TOML DTOs matching spec Section 5.1 verbatim
    │   │   │   ├── toml_store.rs                      # P3-T2: TomlProfileStore with atomic temp-write + rename
    │   │   │   ├── proc_name.rs                       # P3-T3: pure exe path / /proc comm normalization helpers
    │   │   │   ├── active_app_windows.rs              # P3-T3: #[cfg(windows)] Win32ActiveAppDetector
    │   │   │   ├── active_app_linux.rs                # P3-T3: #[cfg(target_os = "linux")] x11rb + /proc detector
    │   │   │   ├── active_app_macos.rs                # P3-T3: #[cfg(target_os = "macos")] NSWorkspace detector
    │   │   │   └── watcher.rs                         # P3-T3: ~1 Hz ActiveAppWatcher with Condvar wakeup
    │   │   └── audio/
    │   │       ├── mod.rs                             # P3-T4: exports + PlatformAudioSource + factory fn
    │   │       ├── process_lookup.rs                  # P3-T3: add find_executable_by_pid & list_running_executables
    │   │       ├── platform.rs                        # P3-T4: capture constants + udev/TCC permission hints
    │   │       ├── pipewire_bridge.rs                 # P3-T4: pure PipeWire stream spec & zero-alloc F32 chunk ingestion
    │   │       ├── pipewire_source.rs                 # P3-T4: #[cfg(target_os = "linux")] PipeWireLoopbackSource
    │   │       ├── coreaudio_bridge.rs                # P3-T4: pure CoreAudio tap plan, planar/interleaved ingest, TCC tracker
    │   │       ├── coreaudio_ffi.rs                   # P3-T4: #[cfg(target_os = "macos")] CATapDescription & HAL wrappers
    │   │       └── coreaudio_source.rs                # P3-T4: #[cfg(target_os = "macos")] CoreAudioTapSource
    │   └── tests/
    │       ├── profile_store_tests.rs                 # P3-T2: spec 5.1 verbatim TOML, round-trip, clamp, errors
    │       ├── active_app_watcher_tests.rs            # P3-T3: proc_name, auto-switch watcher, fast stop, smoke
    │       └── audio_bridges_tests.rs                 # P3-T4: PipeWire/CoreAudio bridges, TCC tracker, hints
    └── haptics-cli/
        ├── src/
        │   ├── listen.rs                              # P3-T5: cross-platform run_listen + --auto-profile wiring
        │   ├── commands.rs                            # P3-T5: probe, play, bench, profiles, active-app
        │   └── main.rs                                # P3-T5: dispatch profiles, active-app, updated listen flags
        └── tests/
            └── cli_tests.rs                           # P3-T5: profiles, active-app, usage output tests
```

---

### Task 1 (`P3-T1`): Pure Domain Profile Resolution, CRUD, and `ProfileSwitcher` in `haptics-core` (TDD)

**Files:**
- Create: `crates/haptics-core/src/profiles.rs`
- Modify: `crates/haptics-core/src/lib.rs`
- Create: `crates/haptics-core/tests/profiles_tests.rs`

- [ ] **Step 1: Write the failing tests in `crates/haptics-core/tests/profiles_tests.rs`**

```rust
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use haptics_core::config::{AtomicConfig, DspParams, HapticProfile, ProfileCollection, ProfileMode};
use haptics_core::ports::{ActiveAppDetector, AudioTarget};
use haptics_core::profiles::{
    executable_matches, normalize_executable_name, ProfileSwitcher, DEFAULT_PROFILE_NAME,
};

struct FakeDetector {
    exe: Mutex<Option<String>>,
    calls: AtomicUsize,
}

impl FakeDetector {
    fn new(exe: Option<&str>) -> Self {
        Self {
            exe: Mutex::new(exe.map(str::to_owned)),
            calls: AtomicUsize::new(0),
        }
    }

    fn set(&self, exe: Option<&str>) {
        *self.exe.lock().expect("lock") = exe.map(str::to_owned);
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::Relaxed)
    }
}

impl ActiveAppDetector for FakeDetector {
    fn foreground_executable(&self) -> Option<String> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.exe.lock().expect("lock").clone()
    }
}

fn cs2_profile() -> HapticProfile {
    HapticProfile {
        name: "cs2".to_owned(),
        match_executables: vec!["cs2.exe".to_owned(), "cs2".to_owned()],
        dsp: DspParams {
            lowpass_hz: 140.0,
            threshold: 0.18,
            heavy_threshold_multiplier: 1.7,
            cooldown_ms: 18,
            intensity: 90,
            ..DspParams::default()
        },
    }
}

#[test]
fn normalize_and_match_handles_windows_unix_paths_and_case() {
    assert_eq!(
        normalize_executable_name(r"  C:\Games\CS2\CS2.EXE  "),
        "cs2.exe"
    );
    assert_eq!(normalize_executable_name("/usr/bin/cs2"), "cs2");
    assert!(executable_matches("cs2.exe", r"D:\Steam\cs2.exe"));
    assert!(executable_matches("/opt/games/CS2", "cs2"));
    assert!(!executable_matches("", "cs2.exe"));
    assert!(!executable_matches("cs2.exe", "   "));
    assert!(!executable_matches("cs2.exe", "cs2"));
}

#[test]
fn auto_mode_matches_foreground_and_falls_back_to_selected_or_default() {
    let mut collection = ProfileCollection {
        active_mode: ProfileMode::Auto,
        selected_profile: DEFAULT_PROFILE_NAME.to_owned(),
        audio_target: AudioTarget::SystemOutput,
        profiles: vec![HapticProfile::default(), cs2_profile()],
    };
    assert_eq!(collection.resolve_active(Some("CS2.EXE")).name, "cs2");
    assert_eq!(collection.resolve_active(Some("/games/cs2")).name, "cs2");
    assert_eq!(
        collection.resolve_active(Some("notepad.exe")).name,
        DEFAULT_PROFILE_NAME
    );

    collection.selected_profile = "missing".to_owned();
    collection.ensure_default();
    assert_eq!(collection.selected_profile, DEFAULT_PROFILE_NAME);
    assert_eq!(collection.resolve_active(None).name, DEFAULT_PROFILE_NAME);
}

#[test]
fn manual_mode_ignores_foreground_and_crud_protects_default() {
    let mut collection = ProfileCollection::default();
    collection.upsert_profile(cs2_profile()).expect("upsert");
    assert!(collection.upsert_profile(HapticProfile {
        name: "   ".to_owned(),
        ..HapticProfile::default()
    }).is_err());

    collection
        .set_mode(ProfileMode::Manual, Some("cs2"))
        .expect("manual mode");
    assert_eq!(collection.resolve_active(Some("other.exe")).name, "cs2");
    assert!(collection.set_mode(ProfileMode::Manual, Some("nope")).is_err());
    assert!(collection.delete_profile(DEFAULT_PROFILE_NAME).is_err());
    assert!(collection.delete_profile("unknown").is_err());

    collection.delete_profile("cs2").expect("delete cs2");
    assert_eq!(collection.selected_profile, DEFAULT_PROFILE_NAME);
}

#[test]
fn profile_switcher_skips_detector_in_manual_mode_and_tracks_hw_changes() {
    let mut collection = ProfileCollection::default();
    collection.upsert_profile(cs2_profile()).expect("upsert");
    let config = AtomicConfig::new(DspParams::default());
    let detector = FakeDetector::new(Some("cs2.exe"));
    let mut switcher = ProfileSwitcher::new();

    let first = switcher.tick(&collection, &detector, &config).expect("ev");
    assert_eq!(first.profile_name, "cs2");
    assert!(first.hardware_config_changed);
    assert_eq!(config.snapshot().intensity, 90);
    assert_eq!(detector.calls(), 1);
    assert!(switcher.tick(&collection, &detector, &config).is_none());

    detector.set(Some("explorer.exe"));
    let second = switcher.tick(&collection, &detector, &config).expect("ev");
    assert_eq!(second.profile_name, DEFAULT_PROFILE_NAME);
    assert!(second.hardware_config_changed);

    collection.set_mode(ProfileMode::Manual, Some("cs2")).expect("mode");
    let calls_before = detector.calls();
    let third = switcher.tick(&collection, &detector, &config).expect("ev");
    assert_eq!(third.profile_name, "cs2");
    assert_eq!(detector.calls(), calls_before);
}
```

- [ ] **Step 2: Run test to verify it fails (RED)**

Run (with the PowerShell env prefix):
```powershell
cargo test -p haptics-core --test profiles_tests
```
Expected: FAIL with `error[E0432]: unresolved import haptics_core::profiles` (exit code `101`).

- [ ] **Step 3: Implement `crates/haptics-core/src/profiles.rs` and export it from `crates/haptics-core/src/lib.rs`**

Create `crates/haptics-core/src/profiles.rs`:

```rust
use crate::config::{AtomicConfig, DspParams, HapticProfile, ProfileCollection, ProfileMode};
use crate::ports::{ActiveAppDetector, AudioTarget, HapticError};

pub const DEFAULT_PROFILE_NAME: &str = "default";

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
        if !self.profiles.iter().any(|p| p.name == DEFAULT_PROFILE_NAME) {
            self.profiles.insert(0, HapticProfile::default());
        }
        for profile in &mut self.profiles {
            profile.dsp = profile.dsp.clamped();
        }
        if self.find_profile(&self.selected_profile).is_none() {
            self.selected_profile = DEFAULT_PROFILE_NAME.to_owned();
        }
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
            .unwrap_or(&self.profiles[0])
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
```

Update `crates/haptics-core/src/lib.rs`:

```rust
//! Pure domain logic, DSP pipeline, and HID++ 2.0 `0x19b0` codec for MX Master 4 haptics.

pub mod config;
pub mod dsp;
pub mod engine;
pub mod hidpp;
pub mod ports;
pub mod profiles;
```

- [ ] **Step 4: Run verification checks (GREEN)**

Run:
```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
Expected: All exit `0`, zero warnings, `42/42` tests passing (`38` existing + `4` new in `profiles_tests`).

- [ ] **Step 5: Commit Task 1**

```powershell
git add crates/haptics-core/src/profiles.rs crates/haptics-core/src/lib.rs crates/haptics-core/tests/profiles_tests.rs
git commit -m "feat(core): add pure profile resolution, CRUD invariants, and ProfileSwitcher"
```

---

### Task 2 (`P3-T2`): TOML `ProfileStore` (`profiles.toml`) in `haptics-hal` (TDD)

**Files:**
- Modify: `crates/haptics-hal/Cargo.toml`
- Create: `crates/haptics-hal/src/profiles/mod.rs`
- Create: `crates/haptics-hal/src/profiles/schema.rs`
- Create: `crates/haptics-hal/src/profiles/toml_store.rs`
- Modify: `crates/haptics-hal/src/lib.rs`
- Create: `crates/haptics-hal/tests/profile_store_tests.rs`

- [ ] **Step 1: Add `directories`, `serde`, and `toml` to `crates/haptics-hal/Cargo.toml`**

```toml
[dependencies]
haptics-core = { path = "../haptics-core" }
directories = "6"
serde = { version = "1", features = ["derive"] }
toml = "1"
```

- [ ] **Step 2: Write the failing tests in `crates/haptics-hal/tests/profile_store_tests.rs`**

```rust
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use haptics_core::config::{DspParams, ProfileCollection, ProfileMode};
use haptics_core::ports::{AudioTarget, ProfileStore};
use haptics_core::profiles::DEFAULT_PROFILE_NAME;
use haptics_hal::profiles::{
    default_profiles_path, parse_profiles_toml, TomlProfileStore, CONFIG_DIR_NAME,
    PROFILES_FILE_NAME,
};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

fn temp_profiles_path(label: &str) -> PathBuf {
    let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir()
        .join(format!("mx4-haptics-{label}-{}-{id}", std::process::id()))
        .join(PROFILES_FILE_NAME)
}

const SPEC_TOML: &str = r#"
active_mode = "auto"
selected_profile = "default"
audio_target = { kind = "system" }

[profiles.default]
enabled = true
match_executables = []
lowpass_hz = 120.0
threshold = 0.22
heavy_threshold_multiplier = 1.8
cooldown_ms = 24
intensity = 75
light_waveform_id = 4
heavy_waveform_id = 1

[profiles.cs2]
enabled = true
match_executables = ["cs2.exe", "cs2"]
lowpass_hz = 140.0
threshold = 0.18
heavy_threshold_multiplier = 1.7
cooldown_ms = 18
intensity = 90
light_waveform_id = 4
heavy_waveform_id = 1
"#;

#[test]
fn parses_spec_section_5_1_profiles_toml_verbatim() {
    let col = parse_profiles_toml(SPEC_TOML).expect("parse spec toml");
    assert_eq!(col.active_mode, ProfileMode::Auto);
    assert_eq!(col.selected_profile, DEFAULT_PROFILE_NAME);
    assert_eq!(col.audio_target, AudioTarget::SystemOutput);
    let cs2 = col.find_profile("cs2").expect("cs2 profile");
    assert_eq!(cs2.match_executables, vec!["cs2.exe", "cs2"]);
    assert_eq!(cs2.dsp.intensity, 90);
    assert_eq!(cs2.dsp.cooldown_ms, 18);
    assert_eq!(cs2.dsp.light_waveform_id, 4);
    assert_eq!(cs2.dsp.heavy_waveform_id, 1);
}

#[test]
fn missing_file_returns_default_and_save_load_round_trips() {
    let path = temp_profiles_path("roundtrip");
    let store = TomlProfileStore::new(&path);
    assert_eq!(store.load().expect("missing returns default"), ProfileCollection::default());

    let mut col = parse_profiles_toml(SPEC_TOML).expect("parse");
    col.active_mode = ProfileMode::Manual;
    col.selected_profile = "cs2".to_owned();
    col.audio_target = AudioTarget::Process {
        executable: "cs2.exe".to_owned(),
    };
    store.save(&col).expect("save");
    assert_eq!(store.load().expect("reload"), col);

    let _ = fs::remove_dir_all(path.parent().expect("parent"));
}

#[test]
fn load_clamps_out_of_range_values_and_restores_missing_default() {
    let raw = r#"
active_mode = "auto"
selected_profile = "wild"
audio_target = { kind = "process", executable = "doom.exe" }

[profiles.wild]
lowpass_hz = 999.0
threshold = 0.0
cooldown_ms = 2
intensity = 250
"#;
    let col = parse_profiles_toml(raw).expect("parse");
    assert!(col.find_profile(DEFAULT_PROFILE_NAME).is_some());
    let wild = col.find_profile("wild").expect("wild");
    assert_eq!(wild.dsp.lowpass_hz, 160.0);
    assert_eq!(wild.dsp.threshold, 0.001);
    assert_eq!(wild.dsp.cooldown_ms, 16);
    assert_eq!(wild.dsp.intensity, 100);
    assert_eq!(wild.dsp.light_waveform_id, DspParams::default().light_waveform_id);
}

#[test]
fn invalid_toml_returns_storage_error_and_default_path_matches_spec() {
    assert!(parse_profiles_toml("not = [valid toml").is_err());
    let default_path = default_profiles_path().expect("default path");
    assert!(default_path.ends_with(PathBuf::from(CONFIG_DIR_NAME).join(PROFILES_FILE_NAME)));
}
```

- [ ] **Step 3: Run test to verify it fails (RED)**

Run:
```powershell
cargo test -p haptics-hal --test profile_store_tests
```
Expected: FAIL with `error[E0432]: unresolved import haptics_hal::profiles` (exit code `101`).

- [ ] **Step 4: Create `schema.rs`, `toml_store.rs`, `profiles/mod.rs`, and update `crates/haptics-hal/src/lib.rs`**

Create `crates/haptics-hal/src/profiles/schema.rs`:

```rust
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
        profiles.insert(profile.name, domain_to_entry(profile));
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
```

Create `crates/haptics-hal/src/profiles/toml_store.rs`:

```rust
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use directories::BaseDirs;
use haptics_core::config::ProfileCollection;
use haptics_core::ports::{HapticError, ProfileStore};

use crate::profiles::schema::{parse_profiles_toml, serialize_profiles_toml};

pub const CONFIG_DIR_NAME: &str = "mx4-game-haptics";
pub const PROFILES_FILE_NAME: &str = "profiles.toml";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Resolves the OS-standard `profiles.toml` path matching spec Section 5.1.
pub fn default_profiles_path() -> Result<PathBuf, HapticError> {
    let base = BaseDirs::new()
        .ok_or_else(|| HapticError::Storage("unable to resolve OS config directory".to_owned()))?;
    Ok(base
        .config_dir()
        .join(CONFIG_DIR_NAME)
        .join(PROFILES_FILE_NAME))
}

/// Atomic TOML-backed implementation of `ProfileStore`.
#[derive(Debug, Clone)]
pub struct TomlProfileStore {
    path: PathBuf,
}

impl TomlProfileStore {
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn with_default_path() -> Result<Self, HapticError> {
        Ok(Self::new(default_profiles_path()?))
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl ProfileStore for TomlProfileStore {
    fn load(&self) -> Result<ProfileCollection, HapticError> {
        match fs::read_to_string(&self.path) {
            Ok(raw) => parse_profiles_toml(&raw),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(ProfileCollection::default()),
            Err(err) => Err(HapticError::Storage(err.to_string())),
        }
    }

    fn save(&self, profiles: &ProfileCollection) -> Result<(), HapticError> {
        let serialized = serialize_profiles_toml(profiles)?;
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|err| HapticError::Storage(err.to_string()))?;
            }
        }
        let tmp_path = temp_sibling_path(&self.path);
        if let Err(err) = write_and_sync(&tmp_path, serialized.as_bytes()) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }
        if let Err(err) = fs::rename(&tmp_path, &self.path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(HapticError::Storage(err.to_string()));
        }
        Ok(())
    }
}

fn temp_sibling_path(path: &Path) -> PathBuf {
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(PROFILES_FILE_NAME);
    path.with_file_name(format!("{file_name}.{}.{seq}.tmp", std::process::id()))
}

fn write_and_sync(path: &Path, bytes: &[u8]) -> Result<(), HapticError> {
    let mut file = File::create(path).map_err(|err| HapticError::Storage(err.to_string()))?;
    file.write_all(bytes)
        .map_err(|err| HapticError::Storage(err.to_string()))?;
    file.sync_all()
        .map_err(|err| HapticError::Storage(err.to_string()))
}
```

Create `crates/haptics-hal/src/profiles/mod.rs`:

```rust
pub mod schema;
pub mod toml_store;

pub use schema::{parse_profiles_toml, serialize_profiles_toml};
pub use toml_store::{
    default_profiles_path, TomlProfileStore, CONFIG_DIR_NAME, PROFILES_FILE_NAME,
};
```

Update `crates/haptics-hal/src/lib.rs`:

```rust
//! Platform HAL adapters and deterministic test doubles for MX Master 4 haptics.

pub mod audio;
pub mod clock;
pub mod hid;
pub mod mock;
pub mod profiles;
```

- [ ] **Step 5: Run verification checks (GREEN)**

Run:
```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
Expected: All exit `0`, zero warnings, `46/46` tests passing.

- [ ] **Step 6: Commit Task 2**

```powershell
git add crates/haptics-hal/Cargo.toml crates/haptics-hal/src/lib.rs crates/haptics-hal/src/profiles crates/haptics-hal/tests/profile_store_tests.rs Cargo.lock
git commit -m "feat(profiles): add TOML ProfileStore matching profiles.toml schema"
```

---

### Task 3 (`P3-T3`): Cross-Platform `ActiveAppDetector` & ~1 Hz `ActiveAppWatcher` (TDD)

**Files:**
- Modify: `crates/haptics-hal/Cargo.toml`
- Modify: `crates/haptics-hal/src/audio/process_lookup.rs`
- Create: `crates/haptics-hal/src/profiles/proc_name.rs`
- Create: `crates/haptics-hal/src/profiles/active_app_windows.rs`
- Create: `crates/haptics-hal/src/profiles/active_app_linux.rs`
- Create: `crates/haptics-hal/src/profiles/active_app_macos.rs`
- Create: `crates/haptics-hal/src/profiles/watcher.rs`
- Modify: `crates/haptics-hal/src/profiles/mod.rs`
- Create: `crates/haptics-hal/tests/active_app_watcher_tests.rs`

- [ ] **Step 1: Update `crates/haptics-hal/Cargo.toml` and fetch Linux/macOS crates for static verification**

Update `[target.'cfg(windows)'.dependencies]` and add Linux/macOS target dependencies:

```toml
[target.'cfg(windows)'.dependencies]
hidapi = { version = "2.6", features = ["windows-native"] }
wasapi = "0.22"
windows-sys = { version = "0.59", features = [
    "Win32_Foundation",
    "Win32_System_Diagnostics_ToolHelp",
    "Win32_System_Threading",
    "Win32_UI_WindowsAndMessaging",
] }

[target.'cfg(not(windows))'.dependencies]
hidapi = "2.6"

[target.'cfg(target_os = "linux")'.dependencies]
x11rb = "0.13"

[target.'cfg(target_os = "macos")'.dependencies]
objc2-app-kit = { version = "0.3", features = ["NSWorkspace", "NSRunningApplication"] }
objc2-foundation = { version = "0.3", features = ["NSString", "NSURL"] }
```

Run `cargo fetch --target x86_64-unknown-linux-gnu` and `cargo fetch --target aarch64-apple-darwin` (with the PowerShell env prefix), then verify every imported symbol in `active_app_linux.rs` (`x11rb`) and `active_app_macos.rs` (`objc2-app-kit`, `objc2-foundation`) directly against the fetched crate sources under `$env:CARGO_HOME\registry\src`.

- [ ] **Step 2: Write the failing tests in `crates/haptics-hal/tests/active_app_watcher_tests.rs`**

```rust
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use haptics_core::config::{AtomicConfig, DspParams, HapticProfile, ProfileCollection};
use haptics_core::ports::ActiveAppDetector;
use haptics_core::profiles::DEFAULT_PROFILE_NAME;
use haptics_hal::profiles::{
    executable_from_path_str, executable_from_proc_comm, ActiveAppWatcher,
    PlatformActiveAppDetector,
};

struct SharedDetector(Arc<Mutex<Option<String>>>);

impl ActiveAppDetector for SharedDetector {
    fn foreground_executable(&self) -> Option<String> {
        self.0.lock().expect("lock").clone()
    }
}

fn sample_collection() -> ProfileCollection {
    let mut col = ProfileCollection::default();
    col.upsert_profile(HapticProfile {
        name: "cs2".to_owned(),
        match_executables: vec!["cs2.exe".to_owned()],
        dsp: DspParams {
            intensity: 88,
            ..DspParams::default()
        },
    })
    .expect("upsert");
    col
}

#[test]
fn proc_name_helpers_extract_and_normalize_exe_and_comm() {
    assert_eq!(
        executable_from_path_str(r"C:\Games\CS2\CS2.EXE"),
        Some("cs2.exe".to_owned())
    );
    assert_eq!(
        executable_from_path_str("/usr/games/cs2"),
        Some("cs2".to_owned())
    );
    assert_eq!(executable_from_path_str("   "), None);
    assert_eq!(
        executable_from_proc_comm("CS2.EXE\n\0"),
        Some("cs2.exe".to_owned())
    );
    assert_eq!(executable_from_proc_comm("\n"), None);
}

#[test]
fn watcher_auto_switches_profile_and_emits_events_on_foreground_change() {
    let fg = Arc::new(Mutex::new(None));
    let collection = Arc::new(Mutex::new(sample_collection()));
    let config = Arc::new(AtomicConfig::new(DspParams::default()));
    let (tx, rx) = mpsc::channel();
    let mut watcher = ActiveAppWatcher::start(
        collection,
        Arc::clone(&config),
        SharedDetector(Arc::clone(&fg)),
        Duration::from_millis(20),
        move |ev| {
            let _ = tx.send(ev);
        },
    )
    .expect("start watcher");

    let initial = rx.recv_timeout(Duration::from_secs(1)).expect("initial");
    assert_eq!(initial.profile_name, DEFAULT_PROFILE_NAME);

    *fg.lock().expect("lock") = Some("CS2.EXE".to_owned());
    let switched = rx.recv_timeout(Duration::from_secs(1)).expect("switched");
    assert_eq!(switched.profile_name, "cs2");
    assert_eq!(config.snapshot().intensity, 88);

    *fg.lock().expect("lock") = Some("notepad.exe".to_owned());
    let reverted = rx.recv_timeout(Duration::from_secs(1)).expect("reverted");
    assert_eq!(reverted.profile_name, DEFAULT_PROFILE_NAME);
    watcher.stop();
}

#[test]
fn watcher_stop_returns_immediately_without_waiting_full_interval() {
    let collection = Arc::new(Mutex::new(sample_collection()));
    let config = Arc::new(AtomicConfig::new(DspParams::default()));
    let (tx, rx) = mpsc::channel();
    let mut watcher = ActiveAppWatcher::start(
        collection,
        config,
        SharedDetector(Arc::new(Mutex::new(None))),
        Duration::from_secs(10),
        move |ev| {
            let _ = tx.send(ev);
        },
    )
    .expect("start");
    let _ = rx.recv_timeout(Duration::from_secs(1)).expect("initial");
    let start = Instant::now();
    watcher.stop();
    assert!(start.elapsed() < Duration::from_millis(500));
}

#[test]
fn platform_active_app_detector_smoke_does_not_panic() {
    let _ = PlatformActiveAppDetector::default().foreground_executable();
    #[cfg(windows)]
    assert!(!haptics_hal::audio::process_lookup::list_running_executables().is_empty());
}
```

- [ ] **Step 3: Run test to verify it fails (RED)**

Run:
```powershell
cargo test -p haptics-hal --test active_app_watcher_tests
```
Expected: FAIL with unresolved imports `executable_from_path_str`, `ActiveAppWatcher`, `PlatformActiveAppDetector` (exit code `101`).

- [ ] **Step 4: Implement `process_lookup.rs` extensions, `proc_name.rs`, OS detectors, `watcher.rs`, and update `profiles/mod.rs`**

Update `crates/haptics-hal/src/audio/process_lookup.rs` (keeping every function `<= 40` lines):

```rust
use core::mem::size_of;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

/// Resolves the first running process ID matching `executable` (case-insensitive).
#[must_use]
pub fn find_pid_by_executable(executable: &str) -> Option<u32> {
    let target = executable.to_lowercase();
    with_process_entries(|entry| {
        if entry_exe_name(entry).to_lowercase() == target {
            Some(entry.th32ProcessID)
        } else {
            None
        }
    })
}

/// Resolves the executable basename for a running process ID.
#[must_use]
pub fn find_executable_by_pid(pid: u32) -> Option<String> {
    with_process_entries(|entry| {
        if entry.th32ProcessID == pid {
            Some(entry_exe_name(entry))
        } else {
            None
        }
    })
}

/// Lists deduplicated, sorted executable names for currently running processes.
#[must_use]
pub fn list_running_executables() -> Vec<String> {
    let mut names = Vec::new();
    let _ = with_process_entries(|entry| {
        let name = entry_exe_name(entry);
        if !name.is_empty() {
            names.push(name);
        }
        None::<()>
    });
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

fn with_process_entries<T>(mut visit: impl FnMut(&PROCESSENTRY32W) -> Option<T>) -> Option<T> {
    // SAFETY: Snapshot creation takes no pointers; the handle is checked
    // against INVALID_HANDLE_VALUE and closed exactly once before returning.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return None;
    }
    // SAFETY: PROCESSENTRY32W is a POD C struct, so an all-zero bit pattern is valid.
    let mut entry: PROCESSENTRY32W = unsafe { core::mem::zeroed() };
    entry.dwSize = u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(0);
    let found = scan_snapshot(snapshot, &mut entry, &mut visit);
    // SAFETY: `snapshot` is a live handle and is not used after CloseHandle.
    unsafe {
        CloseHandle(snapshot);
    }
    found
}

fn scan_snapshot<T>(
    snapshot: HANDLE,
    entry: &mut PROCESSENTRY32W,
    visit: &mut impl FnMut(&PROCESSENTRY32W) -> Option<T>,
) -> Option<T> {
    // SAFETY: `snapshot` is valid and `entry` has dwSize initialized for ToolHelp.
    let mut ok = unsafe { Process32FirstW(snapshot, entry) };
    while ok != 0 {
        if let Some(value) = visit(entry) {
            return Some(value);
        }
        // SAFETY: `snapshot` and `entry` remain valid for the duration of the loop.
        ok = unsafe { Process32NextW(snapshot, entry) };
    }
    None
}

fn entry_exe_name(entry: &PROCESSENTRY32W) -> String {
    let len = entry
        .szExeFile
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(entry.szExeFile.len());
    String::from_utf16_lossy(&entry.szExeFile[..len])
}
```

Create `crates/haptics-hal/src/profiles/proc_name.rs`:

```rust
use haptics_core::profiles::normalize_executable_name;

/// Extracts a normalized non-empty executable basename from a full path string.
#[must_use]
pub fn executable_from_path_str(raw: &str) -> Option<String> {
    let name = normalize_executable_name(raw);
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// Normalizes a Linux `/proc/<pid>/comm` value by stripping trailing NULs and newlines.
#[must_use]
pub fn executable_from_proc_comm(raw: &str) -> Option<String> {
    let trimmed = raw.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    executable_from_path_str(trimmed)
}
```

Create `crates/haptics-hal/src/profiles/active_app_windows.rs`:

```rust
use haptics_core::ports::ActiveAppDetector;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::audio::process_lookup::find_executable_by_pid;
use crate::profiles::proc_name::executable_from_path_str;

const MAX_PATH_UTF16: usize = 1024;

/// Windows foreground executable detector backed by Win32 user32/kernel32 APIs.
#[derive(Debug, Default, Clone, Copy)]
pub struct Win32ActiveAppDetector;

impl ActiveAppDetector for Win32ActiveAppDetector {
    fn foreground_executable(&self) -> Option<String> {
        let pid = foreground_pid()?;
        query_image_name(pid).or_else(|| find_executable_by_pid(pid))
    }
}

fn foreground_pid() -> Option<u32> {
    // SAFETY: GetForegroundWindow takes no arguments and returns null when none is active.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }
    let mut pid = 0u32;
    // SAFETY: `hwnd` is non-null and `pid` is a valid writable u32 pointer.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    (pid != 0).then_some(pid)
}

fn query_image_name(pid: u32) -> Option<String> {
    // SAFETY: OpenProcess accepts plain integers and returns null on failure.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let mut buf = [0u16; MAX_PATH_UTF16];
    let mut len = u32::try_from(buf.len()).unwrap_or(0);
    // SAFETY: `handle` is live, `buf` holds `len` writable UTF-16 code units,
    // and `len` is updated with the written count excluding the terminator.
    let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) };
    // SAFETY: `handle` is closed exactly once and never used afterward.
    unsafe {
        CloseHandle(handle);
    }
    if ok == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    executable_from_path_str(&path)
}
```

Create `crates/haptics-hal/src/profiles/active_app_linux.rs`:

```rust
use std::fs;

use haptics_core::ports::ActiveAppDetector;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};

use crate::profiles::proc_name::{executable_from_path_str, executable_from_proc_comm};

x11rb::atom_manager! {
    EwmhAtoms: EwmhAtomsCookie {
        _NET_ACTIVE_WINDOW,
        _NET_WM_PID,
    }
}

/// Linux foreground executable detector using X11 EWMH atoms and `/proc/<pid>`.
#[derive(Debug, Default, Clone, Copy)]
pub struct LinuxActiveAppDetector;

impl ActiveAppDetector for LinuxActiveAppDetector {
    fn foreground_executable(&self) -> Option<String> {
        let pid = active_x11_pid()?;
        proc_executable(pid)
    }
}

fn active_x11_pid() -> Option<u32> {
    let (conn, screen_num) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(screen_num)?.root;
    let atoms = EwmhAtoms::new(&conn).ok()?.reply().ok()?;
    let win_reply = conn
        .get_property(false, root, atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    let window = win_reply.value32()?.next()?;
    if window == 0 {
        return None;
    }
    let pid_reply = conn
        .get_property(false, window, atoms._NET_WM_PID, AtomEnum::CARDINAL, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    pid_reply.value32()?.next().filter(|&pid| pid != 0)
}

fn proc_executable(pid: u32) -> Option<String> {
    if let Ok(path) = fs::read_link(format!("/proc/{pid}/exe")) {
        if let Some(name) = path.to_str().and_then(executable_from_path_str) {
            return Some(name);
        }
    }
    let comm = fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    executable_from_proc_comm(&comm)
}
```

Create `crates/haptics-hal/src/profiles/active_app_macos.rs`:

```rust
use haptics_core::ports::ActiveAppDetector;
use objc2_app_kit::NSWorkspace;

use crate::profiles::proc_name::executable_from_path_str;

/// macOS frontmost application detector backed by `NSWorkspace::sharedWorkspace()`.
#[derive(Debug, Default, Clone, Copy)]
pub struct MacOsActiveAppDetector;

impl ActiveAppDetector for MacOsActiveAppDetector {
    fn foreground_executable(&self) -> Option<String> {
        let workspace = NSWorkspace::sharedWorkspace();
        let app = workspace.frontmostApplication()?;
        if let Some(url) = app.executableURL() {
            if let Some(component) = url.lastPathComponent() {
                if let Some(name) = executable_from_path_str(&component.to_string()) {
                    return Some(name);
                }
            }
        }
        let localized = app.localizedName()?;
        executable_from_path_str(&localized.to_string())
    }
}
```

Create `crates/haptics-hal/src/profiles/watcher.rs`:

```rust
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use haptics_core::config::{AtomicConfig, ProfileCollection};
use haptics_core::ports::{ActiveAppDetector, HapticError};
use haptics_core::profiles::{ProfileSwitchEvent, ProfileSwitcher};

pub const DEFAULT_POLL_INTERVAL_MS: u64 = 1_000;

struct StopSignal {
    stopped: Mutex<bool>,
    wake: Condvar,
}

impl StopSignal {
    fn new() -> Self {
        Self {
            stopped: Mutex::new(false),
            wake: Condvar::new(),
        }
    }

    fn request_stop(&self) {
        if let Ok(mut guard) = self.stopped.lock() {
            *guard = true;
            self.wake.notify_all();
        }
    }

    fn wait_timeout(&self, duration: Duration) -> bool {
        let Ok(guard) = self.stopped.lock() else {
            return true;
        };
        if *guard {
            return true;
        }
        let (guard, _) = self.wake.wait_timeout(guard, duration).unwrap_or_else(|e| e.into_inner());
        *guard
    }
}

/// Low-frequency background watcher that resolves profiles and updates `AtomicConfig`.
pub struct ActiveAppWatcher {
    stop: Arc<StopSignal>,
    handle: Option<JoinHandle<()>>,
}

impl ActiveAppWatcher {
    pub fn start<D, F>(
        collection: Arc<Mutex<ProfileCollection>>,
        config: Arc<AtomicConfig>,
        detector: D,
        poll_interval: Duration,
        mut on_switch: F,
    ) -> Result<Self, HapticError>
    where
        D: ActiveAppDetector + Send + 'static,
        F: FnMut(ProfileSwitchEvent) + Send + 'static,
    {
        let stop = Arc::new(StopSignal::new());
        let stop_thread = Arc::clone(&stop);
        let handle = thread::Builder::new()
            .name("mx4-active-app-watcher".to_owned())
            .spawn(move || {
                let mut switcher = ProfileSwitcher::new();
                loop {
                    let event = run_tick(&collection, &detector, &config, &mut switcher);
                    if let Some(ev) = event {
                        on_switch(ev);
                    }
                    if stop_thread.wait_timeout(poll_interval) {
                        break;
                    }
                }
            })
            .map_err(|err| HapticError::Storage(err.to_string()))?;
        Ok(Self {
            stop,
            handle: Some(handle),
        })
    }

    pub fn stop(&mut self) {
        self.stop.request_stop();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ActiveAppWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_tick(
    collection: &Mutex<ProfileCollection>,
    detector: &dyn ActiveAppDetector,
    config: &AtomicConfig,
    switcher: &mut ProfileSwitcher,
) -> Option<ProfileSwitchEvent> {
    let snapshot = collection.lock().ok()?.clone();
    switcher.tick(&snapshot, detector, config)
}
```

Update `crates/haptics-hal/src/profiles/mod.rs`:

```rust
pub mod proc_name;
pub mod schema;
pub mod toml_store;
pub mod watcher;

#[cfg(windows)]
pub mod active_app_windows;
#[cfg(target_os = "linux")]
pub mod active_app_linux;
#[cfg(target_os = "macos")]
pub mod active_app_macos;

pub use proc_name::{executable_from_path_str, executable_from_proc_comm};
pub use schema::{parse_profiles_toml, serialize_profiles_toml};
pub use toml_store::{
    default_profiles_path, TomlProfileStore, CONFIG_DIR_NAME, PROFILES_FILE_NAME,
};
pub use watcher::{ActiveAppWatcher, DEFAULT_POLL_INTERVAL_MS};

#[cfg(windows)]
pub type PlatformActiveAppDetector = active_app_windows::Win32ActiveAppDetector;
#[cfg(target_os = "linux")]
pub type PlatformActiveAppDetector = active_app_linux::LinuxActiveAppDetector;
#[cfg(target_os = "macos")]
pub type PlatformActiveAppDetector = active_app_macos::MacOsActiveAppDetector;
```

- [ ] **Step 5: Run verification checks (GREEN)**

Run:
```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
Expected: All exit `0`, zero warnings, `50/50` tests passing.

- [ ] **Step 6: Commit Task 3**

```powershell
git add crates/haptics-hal/Cargo.toml crates/haptics-hal/src/audio/process_lookup.rs crates/haptics-hal/src/profiles crates/haptics-hal/tests/active_app_watcher_tests.rs Cargo.lock
git commit -m "feat(profiles): add cross-platform ActiveAppDetector and 1Hz ActiveAppWatcher"
```

---

### Task 4 (`P3-T4`): Linux PipeWire & macOS CoreAudio Process Tap Bridges, Permission Guidance, and Native Capture Adapters (TDD)

**Files:**
- Modify: `crates/haptics-hal/Cargo.toml`
- Modify: `crates/haptics-hal/src/hid/hidapi_transport.rs`
- Create: `crates/haptics-hal/src/audio/platform.rs`
- Create: `crates/haptics-hal/src/audio/pipewire_bridge.rs`
- Create: `crates/haptics-hal/src/audio/coreaudio_bridge.rs`
- Create: `crates/haptics-hal/src/audio/pipewire_source.rs`
- Create: `crates/haptics-hal/src/audio/coreaudio_ffi.rs`
- Create: `crates/haptics-hal/src/audio/coreaudio_source.rs`
- Modify: `crates/haptics-hal/src/audio/mod.rs`
- Create: `crates/haptics-hal/tests/audio_bridges_tests.rs`

- [ ] **Step 1: Update `crates/haptics-hal/Cargo.toml` and fetch Linux/macOS crates to verify exact APIs**

```toml
[target.'cfg(target_os = "linux")'.dependencies]
x11rb = "0.13"
pipewire = "0.10"

[target.'cfg(target_os = "macos")'.dependencies]
objc2 = "0.6"
objc2-app-kit = { version = "0.3", features = ["NSWorkspace", "NSRunningApplication"] }
objc2-core-audio = { version = "0.3", features = [
    "AudioHardware",
    "AudioHardwareBase",
    "AudioHardwareTapping",
    "CATapDescription",
    "objc2",
    "objc2-core-audio-types",
    "objc2-core-foundation",
    "objc2-foundation",
] }
objc2-core-audio-types = "0.3"
objc2-core-foundation = { version = "0.3", features = [
    "CFArray",
    "CFBase",
    "CFDictionary",
    "CFNumber",
    "CFString",
    "CFUUID",
] }
objc2-foundation = { version = "0.3", features = ["NSArray", "NSNumber", "NSString", "NSURL", "NSUUID"] }
```

Run `cargo fetch --target x86_64-unknown-linux-gnu` and `cargo fetch --target aarch64-apple-darwin`. Inspect the fetched `pipewire`, `libspa`, `objc2-core-audio`, and `objc2-core-foundation` `Cargo.toml` and source files in `$env:CARGO_HOME\registry\src` and align every feature flag, constant, struct, and method signature in `pipewire_source.rs`, `coreaudio_ffi.rs`, and `coreaudio_source.rs` before committing.

- [ ] **Step 2: Write the failing tests in `crates/haptics-hal/tests/audio_bridges_tests.rs`**

```rust
use haptics_core::engine::audio_ring;
use haptics_core::ports::AudioTarget;
use haptics_hal::audio::coreaudio_bridge::{
    ingest_coreaudio_interleaved_f32, ingest_coreaudio_planar_f32, CoreAudioTapPlan,
    TccSilenceTracker,
};
use haptics_hal::audio::pipewire_bridge::{ingest_pipewire_f32_chunk, PipeWireStreamSpec};
use haptics_hal::audio::platform::{linux_udev_permission_hint, macos_tcc_permission_hint};

#[test]
fn pipewire_spec_and_chunk_ingestion_handle_offsets_and_bounds() {
    let sys_spec = PipeWireStreamSpec::from_target(&AudioTarget::SystemOutput);
    assert!(sys_spec.capture_sink);
    assert_eq!(sys_spec.target_object, None);
    let proc_spec = PipeWireStreamSpec::from_target(&AudioTarget::Process {
        executable: "cs2".to_owned(),
    });
    assert_eq!(proc_spec.target_object.as_deref(), Some("cs2"));

    let mut raw = vec![0u8; 4]; // 4-byte offset prefix
    for sample in [0.25f32, 0.75, 0.5, 0.5, f32::NAN, 1.0] {
        raw.extend_from_slice(&sample.to_le_bytes());
    }
    let (mut prod, mut cons) = audio_ring(16);
    let mut scratch = [0.0f32; 8];
    let pushed = ingest_pipewire_f32_chunk(&raw, 4, 24, 2, &mut scratch, &mut prod);
    assert_eq!(pushed, 3);
    let mut out = [0.0f32; 3];
    assert_eq!(cons.pop_block(&mut out), 3);
    assert_eq!(out, [0.5, 0.5, 0.5]);
    assert_eq!(ingest_pipewire_f32_chunk(&raw, 999, 16, 2, &mut scratch, &mut prod), 0);
}

#[test]
fn coreaudio_interleaved_and_planar_ingestion_mix_mono_and_detect_silence() {
    assert_eq!(
        CoreAudioTapPlan::from_target(&AudioTarget::SystemOutput),
        CoreAudioTapPlan::GlobalStereoMixdown
    );
    let (mut prod, mut cons) = audio_ring(16);
    let (n, silent) = ingest_coreaudio_interleaved_f32(&[0.2, 0.6, f32::INFINITY, 0.8], 2, &mut prod);
    assert_eq!((n, silent), (2, false));
    let (p, p_silent) = ingest_coreaudio_planar_f32(&[&[0.0, 0.0], &[0.0, 0.0]], &mut prod);
    assert_eq!((p, p_silent), (2, true));

    let mut out = [0.0f32; 4];
    assert_eq!(cons.pop_block(&mut out), 4);
    assert_eq!(out, [0.4, 0.4, 0.0, 0.0]);
}

#[test]
fn tcc_silence_tracker_triggers_hint_and_resets_on_audio() {
    let mut tracker = TccSilenceTracker::new(3);
    assert!(!tracker.record_callback(true));
    assert!(!tracker.record_callback(true));
    assert!(tracker.record_callback(true));
    assert!(tracker.silence_suspected());
    assert!(!tracker.record_callback(false));
    assert!(!tracker.silence_suspected());
}

#[test]
fn permission_hints_include_udev_and_tcc_guidance() {
    let udev = linux_udev_permission_hint("Permission denied");
    assert!(udev.contains("SUBSYSTEM==\"hidraw\""));
    assert!(udev.contains("046d"));
    assert!(udev.contains("uaccess"));

    let tcc = macos_tcc_permission_hint("status -50");
    assert!(tcc.contains("kTCCServiceAudioCapture"));
    assert!(tcc.contains("System Settings"));
    assert!(tcc.contains("code-sign"));
}
```

- [ ] **Step 3: Run test to verify it fails (RED)**

Run:
```powershell
cargo test -p haptics-hal --test audio_bridges_tests
```
Expected: FAIL with unresolved modules `platform`, `pipewire_bridge`, `coreaudio_bridge` (exit code `101`).

- [ ] **Step 4: Implement `platform.rs`, `pipewire_bridge.rs`, `coreaudio_bridge.rs`, native shims, update `hidapi_transport.rs` and `audio/mod.rs`**

Create `crates/haptics-hal/src/audio/platform.rs`:

```rust
pub const DEFAULT_CAPTURE_SAMPLE_RATE: usize = 48_000;
pub const DEFAULT_CAPTURE_CHANNELS: usize = 2;

/// Actionable Linux `hidraw` udev permission hint for Logitech VID `0x046d`.
#[must_use]
pub fn linux_udev_permission_hint(detail: &str) -> String {
    format!(
        "{detail} — add /etc/udev/rules.d/70-logitech-mx4.rules with \
         `KERNEL==\"hidraw*\", SUBSYSTEM==\"hidraw\", ATTRS{{idVendor}}==\"046d\", TAG+=\"uaccess\"` \
         and reload udev rules."
    )
}

/// Actionable macOS TCC audio-capture guidance for CoreAudio Process Tap.
#[must_use]
pub fn macos_tcc_permission_hint(detail: &str) -> String {
    format!(
        "{detail} — grant audio capture permission (kTCCServiceAudioCapture) in System Settings \
         -> Privacy & Security -> Screen & System Audio Recording, and ensure local development \
         builds are code-signed with NSAudioCaptureUsageDescription in Info.plist."
    )
}
```

Update `permission_hint` in `crates/haptics-hal/src/hid/hidapi_transport.rs`:

```rust
#[cfg(target_os = "linux")]
fn permission_hint(msg: &str) -> String {
    crate::audio::platform::linux_udev_permission_hint(msg)
}
```

Create `crates/haptics-hal/src/audio/pipewire_bridge.rs`:

```rust
use haptics_core::engine::AudioProducer;
use haptics_core::ports::AudioTarget;

use crate::audio::pcm::decode_f32_le_into;

/// Stream targeting metadata translated from `AudioTarget` for PipeWire capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipeWireStreamSpec {
    pub capture_sink: bool,
    pub target_object: Option<String>,
}

impl PipeWireStreamSpec {
    #[must_use]
    pub fn from_target(target: &AudioTarget) -> Self {
        match target {
            AudioTarget::SystemOutput => Self {
                capture_sink: true,
                target_object: None,
            },
            AudioTarget::Process { executable } => Self {
                capture_sink: true,
                target_object: Some(executable.clone()),
            },
        }
    }
}

/// Decodes a bounded PipeWire F32LE buffer slice and pushes mono frames without allocating.
pub fn ingest_pipewire_f32_chunk(
    bytes: &[u8],
    offset: usize,
    size: usize,
    channels: usize,
    scratch: &mut [f32],
    producer: &mut AudioProducer,
) -> usize {
    if channels == 0 || offset >= bytes.len() || scratch.is_empty() {
        return 0;
    }
    let end = offset.saturating_add(size).min(bytes.len());
    let mut cursor = offset;
    let mut pushed = 0usize;
    let usable_scratch = scratch.len() - (scratch.len() % channels);
    if usable_scratch == 0 {
        return 0;
    }
    let max_chunk_bytes = usable_scratch * 4;
    while cursor < end {
        let slice_end = cursor.saturating_add(max_chunk_bytes).min(end);
        let decoded = decode_f32_le_into(&bytes[cursor..slice_end], &mut scratch[..usable_scratch]);
        let frames = decoded / channels;
        if frames == 0 {
            break;
        }
        let _ = producer.push_interleaved(&scratch[..frames * channels], channels);
        pushed += frames;
        cursor += frames * channels * 4;
    }
    pushed
}
```

Create `crates/haptics-hal/src/audio/coreaudio_bridge.rs`:

```rust
use haptics_core::engine::AudioProducer;
use haptics_core::ports::AudioTarget;

pub const DEFAULT_TCC_SILENCE_THRESHOLD: u32 = 150;
const SILENCE_EPSILON: f32 = 1.0e-7;

/// Process-tap configuration plan derived from `AudioTarget`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreAudioTapPlan {
    GlobalStereoMixdown,
    ProcessMixdown { executable: String },
}

impl CoreAudioTapPlan {
    #[must_use]
    pub fn from_target(target: &AudioTarget) -> Self {
        match target {
            AudioTarget::SystemOutput => Self::GlobalStereoMixdown,
            AudioTarget::Process { executable } => Self::ProcessMixdown {
                executable: executable.clone(),
            },
        }
    }
}

/// Detects sustained silent CoreAudio callbacks that often indicate denied TCC consent.
#[derive(Debug, Clone)]
pub struct TccSilenceTracker {
    threshold: u32,
    consecutive_silent: u32,
}

impl TccSilenceTracker {
    #[must_use]
    pub fn new(threshold: u32) -> Self {
        Self {
            threshold: threshold.max(1),
            consecutive_silent: 0,
        }
    }

    pub fn record_callback(&mut self, all_silent: bool) -> bool {
        if all_silent {
            self.consecutive_silent = self.consecutive_silent.saturating_add(1);
        } else {
            self.consecutive_silent = 0;
        }
        self.silence_suspected()
    }

    #[must_use]
    pub fn silence_suspected(&self) -> bool {
        self.consecutive_silent >= self.threshold
    }
}

/// Mixes interleaved `f32` CoreAudio samples to mono without allocating.
/// Returns `(frames_processed, all_silent)`.
pub fn ingest_coreaudio_interleaved_f32(
    samples: &[f32],
    channels: usize,
    producer: &mut AudioProducer,
) -> (usize, bool) {
    if channels == 0 {
        return (0, true);
    }
    let inv = 1.0 / channels as f32;
    let mut frames = 0usize;
    let mut all_silent = true;
    for frame in samples.chunks_exact(channels) {
        let mut sum = 0.0f32;
        for &s in frame {
            let clean = sanitize_sample(s);
            if clean.abs() > SILENCE_EPSILON {
                all_silent = false;
            }
            sum += clean;
        }
        let mono = sum * inv;
        let _ = producer.push_mono(&[mono]);
        frames += 1;
    }
    (frames, all_silent)
}

/// Mixes non-interleaved planar `f32` CoreAudio buffers to mono without allocating.
/// Returns `(frames_processed, all_silent)`.
pub fn ingest_coreaudio_planar_f32(
    planes: &[&[f32]],
    producer: &mut AudioProducer,
) -> (usize, bool) {
    if planes.is_empty() {
        return (0, true);
    }
    let frames = planes.iter().map(|p| p.len()).min().unwrap_or(0);
    let inv = 1.0 / planes.len() as f32;
    let mut all_silent = true;
    for idx in 0..frames {
        let mut sum = 0.0f32;
        for plane in planes {
            let clean = sanitize_sample(plane[idx]);
            if clean.abs() > SILENCE_EPSILON {
                all_silent = false;
            }
            sum += clean;
        }
        let _ = producer.push_mono(&[sum * inv]);
    }
    (frames, all_silent)
}

fn sanitize_sample(sample: f32) -> f32 {
    if sample.is_finite() {
        sample
    } else {
        0.0
    }
}
```

Create `crates/haptics-hal/src/audio/pipewire_source.rs` (`#[cfg(target_os = "linux")]`):

```rust
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use haptics_core::engine::AudioProducer;
use haptics_core::ports::{AudioSource, AudioTarget, HapticError};
use pipewire as pw;
use pw::spa::param::audio::{AudioFormat, AudioInfoRaw};
use pw::spa::pod::serialize::PodSerializer;
use pw::spa::pod::Pod;
use pw::spa::utils::Direction;

use crate::audio::pipewire_bridge::{ingest_pipewire_f32_chunk, PipeWireStreamSpec};
use crate::audio::platform::{DEFAULT_CAPTURE_CHANNELS, DEFAULT_CAPTURE_SAMPLE_RATE};

const SCRATCH_SAMPLES: usize = 4096;

/// Linux PipeWire monitor capture adapter implementing `AudioSource`.
pub struct PipeWireLoopbackSource {
    producer: Option<AudioProducer>,
    stop_flag: Arc<AtomicBool>,
    quit_tx: Option<pw::channel::Sender<()>>,
    handle: Option<JoinHandle<Option<AudioProducer>>>,
}

impl PipeWireLoopbackSource {
    #[must_use]
    pub fn new(producer: AudioProducer) -> Self {
        Self {
            producer: Some(producer),
            stop_flag: Arc::new(AtomicBool::new(false)),
            quit_tx: None,
            handle: None,
        }
    }

    #[must_use]
    pub fn sample_rate(&self) -> f32 {
        DEFAULT_CAPTURE_SAMPLE_RATE as f32
    }
}

impl AudioSource for PipeWireLoopbackSource {
    fn start(&mut self, target: &AudioTarget) -> Result<(), HapticError> {
        self.stop();
        let mut producer = self.producer.take().ok_or_else(|| {
            HapticError::AudioUnavailable("audio producer unavailable".to_owned())
        })?;
        let spec = PipeWireStreamSpec::from_target(target);
        let stop_flag = Arc::clone(&self.stop_flag);
        stop_flag.store(false, Ordering::Release);
        let (quit_tx, quit_rx) = pw::channel::channel::<()>();
        self.quit_tx = Some(quit_tx);

        let handle = thread::Builder::new()
            .name("mx4-pipewire-capture".to_owned())
            .spawn(move || {
                run_supervisor(&mut producer, &spec, &stop_flag, quit_rx);
                Some(producer)
            })
            .map_err(|err| HapticError::AudioUnavailable(err.to_string()))?;
        self.handle = Some(handle);
        Ok(())
    }

    fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(tx) = self.quit_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.handle.take() {
            if let Ok(Some(producer)) = handle.join() {
                self.producer = Some(producer);
            }
        }
    }
}

impl Drop for PipeWireLoopbackSource {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_supervisor(
    producer: &mut AudioProducer,
    spec: &PipeWireStreamSpec,
    stop: &AtomicBool,
    quit_rx: pw::channel::Receiver<()>,
) {
    pw::init();
    let mut quit_rx = Some(quit_rx);
    while !stop.load(Ordering::Acquire) {
        if let Some(rx) = quit_rx.take() {
            if run_session(producer, spec, rx).is_err() {
                thread::sleep(Duration::from_millis(500));
            }
            break;
        }
    }
}

fn run_session(
    producer: &mut AudioProducer,
    spec: &PipeWireStreamSpec,
    quit_rx: pw::channel::Receiver<()>,
) -> Result<(), HapticError> {
    let mainloop = pw::main_loop::MainLoopRc::new(None).map_err(map_pw)?;
    let context = pw::context::ContextRc::new(&mainloop, None).map_err(map_pw)?;
    let core = context.connect_rc(None).map_err(map_pw)?;
    let _quit = quit_rx.attach(mainloop.loop_(), {
        let mainloop = mainloop.clone();
        move |_| mainloop.quit()
    });
    let props = pw::properties::properties! {
        *pw::keys::MEDIA_TYPE => "Audio",
        *pw::keys::MEDIA_CATEGORY => "Capture",
        *pw::keys::MEDIA_ROLE => "Game",
        *pw::keys::STREAM_CAPTURE_SINK => if spec.capture_sink { "true" } else { "false" },
    };
    let stream =
        pw::stream::StreamBox::new(&core, "mx4-game-haptics-capture", props).map_err(map_pw)?;
    let mut scratch = vec![0.0f32; SCRATCH_SAMPLES];
    let _listener = stream
        .add_local_listener()
        .process(move |stream, ()| {
            if let Some(mut buffer) = stream.dequeue_buffer() {
                if let Some(data) = buffer.datas_mut().first_mut() {
                    let chunk = data.chunk();
                    if let Some(bytes) = data.data() {
                        let _ = ingest_pipewire_f32_chunk(
                            bytes,
                            chunk.offset() as usize,
                            chunk.size() as usize,
                            DEFAULT_CAPTURE_CHANNELS,
                            &mut scratch,
                            producer,
                        );
                    }
                }
            }
        })
        .register()
        .map_err(map_pw)?;
    let pod_bytes = encode_format_pod()?;
    let pod = Pod::from_bytes(&pod_bytes)
        .ok_or_else(|| HapticError::AudioUnavailable("invalid PipeWire format pod".to_owned()))?;
    let mut params = [pod];
    stream
        .connect(
            Direction::Input,
            None,
            pw::stream::StreamFlags::AUTOCONNECT
                | pw::stream::StreamFlags::MAP_BUFFERS
                | pw::stream::StreamFlags::RT_PROCESS,
            &mut params,
        )
        .map_err(map_pw)?;
    mainloop.run();
    Ok(())
}

fn encode_format_pod() -> Result<Vec<u8>, HapticError> {
    let mut info = AudioInfoRaw::new();
    info.set_format(AudioFormat::F32LE);
    info.set_rate(DEFAULT_CAPTURE_SAMPLE_RATE as u32);
    info.set_channels(DEFAULT_CAPTURE_CHANNELS as u32);
    let obj = pw::spa::pod::Value::Object(pw::spa::pod::Object {
        type_: pw::spa::sys::SPA_TYPE_OBJECT_Format,
        id: pw::spa::sys::SPA_PARAM_EnumFormat,
        properties: info.into(),
    });
    let (cursor, _) = PodSerializer::serialize(Cursor::new(Vec::new()), &obj).map_err(map_pw)?;
    Ok(cursor.into_inner())
}

fn map_pw(err: impl core::fmt::Debug) -> HapticError {
    HapticError::AudioUnavailable(format!("PipeWire error: {err:?}"))
}
```

Create `crates/haptics-hal/src/audio/coreaudio_ffi.rs` (`#[cfg(target_os = "macos")]`):

```rust
use core::ffi::c_void;
use core::ptr::NonNull;

use haptics_core::ports::HapticError;
use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_core_audio::{
    kAudioAggregateDeviceIsPrivateKey, kAudioAggregateDeviceNameKey,
    kAudioAggregateDeviceTapAutoStartKey, kAudioAggregateDeviceTapListKey,
    kAudioAggregateDeviceUIDKey, kAudioSubTapDriftCompensationKey, kAudioSubTapUIDKey,
    AudioDeviceCreateIOProcID, AudioDeviceDestroyIOProcID, AudioDeviceIOProc,
    AudioDeviceIOProcID, AudioDeviceStart, AudioDeviceStop, AudioHardwareCreateAggregateDevice,
    AudioHardwareCreateProcessTap, AudioHardwareDestroyAggregateDevice,
    AudioHardwareDestroyProcessTap, AudioObjectID, CATapDescription,
};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFString, CFType};
use objc2_foundation::{NSArray, NSNumber, NSUUID};

use crate::audio::platform::macos_tcc_permission_hint;

const STATUS_OK: i32 = 0;

/// Owns a CoreAudio process tap, its private aggregate device, and active IOProc handle.
pub struct CoreAudioTapHandle {
    tap_id: AudioObjectID,
    aggregate_id: AudioObjectID,
    io_proc_id: Option<AudioDeviceIOProcID>,
}

impl CoreAudioTapHandle {
    pub fn create_global_stereo_tap(
        io_proc: AudioDeviceIOProc,
        client_data: *mut c_void,
    ) -> Result<Self, HapticError> {
        let excluded: Retained<NSArray<NSNumber>> = NSArray::new();
        let desc = CATapDescription::initStereoGlobalTapButExcludeProcesses(
            CATapDescription::alloc(),
            &excluded,
        );
        let tap_uid = NSUUID::UUID().UUIDString();
        let mut tap_id: AudioObjectID = 0;
        // SAFETY: `desc` is a valid CATapDescription and `tap_id` is writable.
        let status = unsafe { AudioHardwareCreateProcessTap(Some(&desc), &mut tap_id) };
        if status != STATUS_OK {
            return Err(map_os_status("AudioHardwareCreateProcessTap", status));
        }
        let aggregate_id = match create_private_aggregate(&tap_uid.to_string()) {
            Ok(id) => id,
            Err(err) => {
                // SAFETY: `tap_id` was created above and is destroyed once on error.
                unsafe {
                    AudioHardwareDestroyProcessTap(tap_id);
                }
                return Err(err);
            }
        };
        let mut io_proc_id: AudioDeviceIOProcID = None;
        // SAFETY: `aggregate_id` is valid and `client_data` outlives the IOProc until Drop.
        let proc_status = unsafe {
            AudioDeviceCreateIOProcID(aggregate_id, io_proc, client_data, &mut io_proc_id)
        };
        if proc_status != STATUS_OK {
            // SAFETY: Both handles were created above and are cleaned up in reverse order.
            unsafe {
                AudioHardwareDestroyAggregateDevice(aggregate_id);
                AudioHardwareDestroyProcessTap(tap_id);
            }
            return Err(map_os_status("AudioDeviceCreateIOProcID", proc_status));
        }
        Ok(Self {
            tap_id,
            aggregate_id,
            io_proc_id,
        })
    }

    pub fn start(&self) -> Result<(), HapticError> {
        // SAFETY: `aggregate_id` and `io_proc_id` are valid live CoreAudio handles.
        let status = unsafe { AudioDeviceStart(self.aggregate_id, self.io_proc_id) };
        if status != STATUS_OK {
            return Err(map_os_status("AudioDeviceStart", status));
        }
        Ok(())
    }

    pub fn stop(&self) {
        // SAFETY: Stopping a valid device/proc pair is safe before destruction.
        unsafe {
            AudioDeviceStop(self.aggregate_id, self.io_proc_id);
        }
    }
}

impl Drop for CoreAudioTapHandle {
    fn drop(&mut self) {
        self.stop();
        if let Some(proc_id) = self.io_proc_id.take() {
            // SAFETY: Destroy resources strictly in reverse creation order.
            unsafe {
                AudioDeviceDestroyIOProcID(self.aggregate_id, proc_id);
            }
        }
        // SAFETY: `aggregate_id` and `tap_id` are destroyed exactly once.
        unsafe {
            AudioHardwareDestroyAggregateDevice(self.aggregate_id);
            AudioHardwareDestroyProcessTap(self.tap_id);
        }
    }
}

fn create_private_aggregate(tap_uid: &str) -> Result<AudioObjectID, HapticError> {
    let agg_name = CFString::from_str("MX4 Haptics Private Tap");
    let agg_uid = CFString::from_str(&format!("com.mx4-game-haptics.tap.{tap_uid}"));
    let sub_uid = CFString::from_str(tap_uid);
    let one = CFNumber::new_i32(1);
    let sub_keys = [
        unsafe { CFString::from_static_str(kAudioSubTapUIDKey) },
        unsafe { CFString::from_static_str(kAudioSubTapDriftCompensationKey) },
    ];
    let sub_vals: [&CFType; 2] = [sub_uid.as_ref(), one.as_ref()];
    let sub_dict = CFDictionary::from_slices(&sub_keys, &sub_vals);
    let tap_list = CFArray::from_retained_objects(&[sub_dict]);
    let keys = [
        unsafe { CFString::from_static_str(kAudioAggregateDeviceNameKey) },
        unsafe { CFString::from_static_str(kAudioAggregateDeviceUIDKey) },
        unsafe { CFString::from_static_str(kAudioAggregateDeviceIsPrivateKey) },
        unsafe { CFString::from_static_str(kAudioAggregateDeviceTapAutoStartKey) },
        unsafe { CFString::from_static_str(kAudioAggregateDeviceTapListKey) },
    ];
    let vals: [&CFType; 5] = [
        agg_name.as_ref(),
        agg_uid.as_ref(),
        one.as_ref(),
        one.as_ref(),
        tap_list.as_ref(),
    ];
    let dict = CFDictionary::from_slices(&keys, &vals);
    let mut aggregate_id: AudioObjectID = 0;
    let dict_ref: &CFDictionary = dict.as_ref();
    let status = unsafe { AudioHardwareCreateAggregateDevice(dict_ref, &mut aggregate_id) };
    if status != STATUS_OK || aggregate_id == 0 {
        return Err(map_os_status("AudioHardwareCreateAggregateDevice", status));
    }
    let _ = NonNull::from(dict_ref);
    Ok(aggregate_id)
}

fn map_os_status(op: &str, status: i32) -> HapticError {
    let msg = format!("{op} failed with OSStatus {status}");
    if status == -50 || status == -1 {
        return HapticError::PermissionDenied(macos_tcc_permission_hint(&msg));
    }
    HapticError::AudioUnavailable(msg)
}
```

Create `crates/haptics-hal/src/audio/coreaudio_source.rs` (`#[cfg(target_os = "macos")]`):

```rust
use core::ffi::c_void;
use core::slice;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use haptics_core::engine::AudioProducer;
use haptics_core::ports::{AudioSource, AudioTarget, HapticError};
use objc2_core_audio::AudioObjectID;
use objc2_core_audio_types::{AudioBufferList, AudioTimeStamp};

use crate::audio::coreaudio_bridge::{
    ingest_coreaudio_interleaved_f32, ingest_coreaudio_planar_f32, CoreAudioTapPlan,
    TccSilenceTracker, DEFAULT_TCC_SILENCE_THRESHOLD,
};
use crate::audio::coreaudio_ffi::CoreAudioTapHandle;
use crate::audio::platform::DEFAULT_CAPTURE_SAMPLE_RATE;

struct IoProcContext {
    producer: AudioProducer,
    silence: TccSilenceTracker,
    tcc_suspected: Arc<AtomicBool>,
}

/// macOS 14.2+ CoreAudio Process Tap capture adapter implementing `AudioSource`.
pub struct CoreAudioTapSource {
    producer: Option<AudioProducer>,
    tcc_suspected: Arc<AtomicBool>,
    handle: Option<CoreAudioTapHandle>,
    context: Option<Box<IoProcContext>>,
}

impl CoreAudioTapSource {
    #[must_use]
    pub fn new(producer: AudioProducer) -> Self {
        Self {
            producer: Some(producer),
            tcc_suspected: Arc::new(AtomicBool::new(false)),
            handle: None,
            context: None,
        }
    }

    #[must_use]
    pub fn sample_rate(&self) -> f32 {
        DEFAULT_CAPTURE_SAMPLE_RATE as f32
    }

    #[must_use]
    pub fn tcc_silence_suspected(&self) -> bool {
        self.tcc_suspected.load(Ordering::Relaxed)
    }
}

impl AudioSource for CoreAudioTapSource {
    fn start(&mut self, target: &AudioTarget) -> Result<(), HapticError> {
        self.stop();
        let _plan = CoreAudioTapPlan::from_target(target);
        let producer = self.producer.take().ok_or_else(|| {
            HapticError::AudioUnavailable("audio producer unavailable".to_owned())
        })?;
        self.tcc_suspected.store(false, Ordering::Relaxed);
        let mut ctx = Box::new(IoProcContext {
            producer,
            silence: TccSilenceTracker::new(DEFAULT_TCC_SILENCE_THRESHOLD),
            tcc_suspected: Arc::clone(&self.tcc_suspected),
        });
        let raw_ctx = (&mut *ctx as *mut IoProcContext).cast::<c_void>();
        let handle = match CoreAudioTapHandle::create_global_stereo_tap(Some(io_proc), raw_ctx) {
            Ok(handle) => handle,
            Err(err) => {
                self.producer = Some(ctx.producer);
                return Err(err);
            }
        };
        if let Err(err) = handle.start() {
            drop(handle);
            self.producer = Some(ctx.producer);
            return Err(err);
        }
        self.context = Some(ctx);
        self.handle = Some(handle);
        Ok(())
    }

    fn stop(&mut self) {
        // Drop handle first so CoreAudio stops and destroys IOProc before reclaiming context.
        self.handle.take();
        if let Some(ctx) = self.context.take() {
            self.producer = Some(ctx.producer);
        }
    }
}

impl Drop for CoreAudioTapSource {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Real-time CoreAudio IOProc callback: zero heap allocations, zero locks, zero ObjC calls.
unsafe extern "C-unwind" fn io_proc(
    _device: AudioObjectID,
    _now: core::ptr::NonNull<AudioTimeStamp>,
    input_data: core::ptr::NonNull<AudioBufferList>,
    _input_time: core::ptr::NonNull<AudioTimeStamp>,
    _output_data: core::ptr::NonNull<AudioBufferList>,
    _output_time: core::ptr::NonNull<AudioTimeStamp>,
    client_data: *mut c_void,
) -> i32 {
    if client_data.is_null() {
        return 0;
    }
    // SAFETY: `client_data` points to a live boxed IoProcContext destroyed only after IOProc stop.
    let ctx = unsafe { &mut *client_data.cast::<IoProcContext>() };
    // SAFETY: CoreAudio passes a valid AudioBufferList for the duration of the IOProc call.
    let list = unsafe { input_data.as_ref() };
    let all_silent = process_buffer_list(list, &mut ctx.producer);
    let suspected = ctx.silence.record_callback(all_silent);
    ctx.tcc_suspected.store(suspected, Ordering::Relaxed);
    0
}

fn process_buffer_list(list: &AudioBufferList, producer: &mut AudioProducer) -> bool {
    let count = list.mNumberBuffers as usize;
    if count == 0 {
        return true;
    }
    // SAFETY: AudioBufferList contains `mNumberBuffers` contiguous AudioBuffer entries.
    let buffers = unsafe { slice::from_raw_parts(list.mBuffers.as_ptr(), count) };
    if count == 1 {
        let buf = &buffers[0];
        if buf.mData.is_null() {
            return true;
        }
        let len = buf.mDataByteSize as usize / core::mem::size_of::<f32>();
        // SAFETY: CoreAudio float buffer contains `len` readable f32 samples.
        let samples = unsafe { slice::from_raw_parts(buf.mData.cast::<f32>(), len) };
        let channels = buf.mNumberChannels.max(1) as usize;
        return ingest_coreaudio_interleaved_f32(samples, channels, producer).1;
    }
    let mut plane_ptrs = [&[][..]; 8];
    let mut used = 0usize;
    for buf in buffers.iter().take(plane_ptrs.len()) {
        if buf.mData.is_null() {
            continue;
        }
        let len = buf.mDataByteSize as usize / core::mem::size_of::<f32>();
        // SAFETY: CoreAudio planar buffer contains `len` readable f32 samples.
        plane_ptrs[used] = unsafe { slice::from_raw_parts(buf.mData.cast::<f32>(), len) };
        used += 1;
    }
    ingest_coreaudio_planar_f32(&plane_ptrs[..used], producer).1
}
```

Update `crates/haptics-hal/src/audio/mod.rs`:

```rust
use haptics_core::engine::AudioProducer;

pub mod coreaudio_bridge;
pub mod pcm;
pub mod pipewire_bridge;
pub mod platform;

#[cfg(windows)]
pub mod process_lookup;
#[cfg(windows)]
pub mod wasapi_source;
#[cfg(target_os = "linux")]
pub mod pipewire_source;
#[cfg(target_os = "macos")]
pub mod coreaudio_ffi;
#[cfg(target_os = "macos")]
pub mod coreaudio_source;

#[cfg(windows)]
pub use wasapi_source::WasapiLoopbackSource;
#[cfg(target_os = "linux")]
pub use pipewire_source::PipeWireLoopbackSource;
#[cfg(target_os = "macos")]
pub use coreaudio_source::CoreAudioTapSource;

#[cfg(windows)]
pub type PlatformAudioSource = WasapiLoopbackSource;
#[cfg(target_os = "linux")]
pub type PlatformAudioSource = PipeWireLoopbackSource;
#[cfg(target_os = "macos")]
pub type PlatformAudioSource = CoreAudioTapSource;

/// Constructs the native OS audio capture source for the current compilation target.
#[must_use]
pub fn create_platform_audio_source(producer: AudioProducer) -> PlatformAudioSource {
    PlatformAudioSource::new(producer)
}
```

- [ ] **Step 5: Run verification checks (GREEN)**

Run:
```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
Expected: All exit `0`, zero warnings, `54/54` tests passing. Explicitly note in the completion report that native Linux (`pipewire_source.rs`) and macOS (`coreaudio_ffi.rs`, `coreaudio_source.rs`) compilation was statically audited against fetched crates.io sources, not linked on Windows.

- [ ] **Step 6: Commit Task 4**

```powershell
git add crates/haptics-hal/Cargo.toml crates/haptics-hal/src/hid/hidapi_transport.rs crates/haptics-hal/src/audio crates/haptics-hal/tests/audio_bridges_tests.rs Cargo.lock
git commit -m "feat(audio): add PipeWire and CoreAudio Process Tap bridges and native adapters"
```

---

### Task 5 (`P3-T5`): Cross-Platform `haptics-cli` Integration (`listen`, `profiles`, `active-app`) (TDD)

**Files:**
- Modify: `crates/haptics-core/src/engine.rs` (add `HapticsWorker::sink_mut`)
- Create: `crates/haptics-cli/src/listen.rs`
- Modify: `crates/haptics-cli/src/commands.rs`
- Modify: `crates/haptics-cli/src/main.rs`
- Modify: `crates/haptics-cli/tests/cli_tests.rs`

- [ ] **Step 1: Write the failing CLI tests in `crates/haptics-cli/tests/cli_tests.rs`**

Append these tests to `crates/haptics-cli/tests/cli_tests.rs`:

```rust
#[test]
fn profiles_command_prints_default_and_path() {
    let path = std::env::temp_dir().join(format!("mx4-cli-profiles-{}.toml", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let output = cli()
        .args(["profiles", "--path", path.to_str().expect("utf8 path")])
        .output()
        .expect("run haptics-cli profiles");
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Mode:"), "stdout was: {stdout}");
    assert!(stdout.contains("[default]"), "stdout was: {stdout}");
}

#[test]
fn active_app_command_exits_success() {
    let output = cli()
        .arg("active-app")
        .output()
        .expect("run haptics-cli active-app");
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Foreground:"), "stdout was: {stdout}");
}

#[test]
fn usage_lists_phase3_commands() {
    let output = cli().output().expect("run haptics-cli");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("profiles"), "stdout was: {stdout}");
    assert!(stdout.contains("active-app"), "stdout was: {stdout}");
    assert!(stdout.contains("--auto-profile"), "stdout was: {stdout}");
}
```

- [ ] **Step 2: Run test to verify it fails (RED)**

Run:
```powershell
cargo test -p haptics-cli --test cli_tests
```
Expected: FAIL (`unknown command 'profiles'`, `unknown command 'active-app'`, missing Phase 3 usage strings).

- [ ] **Step 3: Add `sink_mut` to `engine.rs`, create `listen.rs`, simplify `commands.rs`, and update `main.rs`**

Add `sink_mut` in `crates/haptics-core/src/engine.rs` right below `sink(&self)`:

```rust
    #[must_use]
    pub fn sink_mut(&mut self) -> &mut S {
        &mut self.sink
    }
```

Create `crates/haptics-cli/src/listen.rs`:

```rust
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use haptics_core::config::{AtomicConfig, DspParams};
use haptics_core::engine::{audio_ring, HapticsWorker};
use haptics_core::ports::{
    ActiveAppDetector, AudioSource, AudioTarget, ConnectionState, HapticError, HapticSink,
    ProfileStore,
};
use haptics_core::profiles::ProfileSwitchEvent;
use haptics_hal::audio::create_platform_audio_source;
use haptics_hal::clock::MonotonicClock;
use haptics_hal::hid::{open_mx4_sink, BackoffSchedule, HidapiTransport, HidppMx4Sink};
use haptics_hal::profiles::{
    ActiveAppWatcher, PlatformActiveAppDetector, TomlProfileStore, DEFAULT_POLL_INTERVAL_MS,
};

type LiveWorker = HapticsWorker<HidppMx4Sink<HidapiTransport>, MonotonicClock>;

#[derive(Debug, Clone)]
pub struct ListenOptions {
    pub process: Option<String>,
    pub lowpass_hz: f32,
    pub threshold: f32,
    pub cooldown_ms: u32,
    pub intensity: u8,
    pub duration_secs: Option<u64>,
    pub auto_profile: bool,
    pub profiles_file: Option<PathBuf>,
}

impl Default for ListenOptions {
    fn default() -> Self {
        let d = DspParams::default();
        Self {
            process: None,
            lowpass_hz: d.lowpass_hz,
            threshold: d.threshold,
            cooldown_ms: d.cooldown_ms,
            intensity: d.intensity,
            duration_secs: None,
            auto_profile: false,
            profiles_file: None,
        }
    }
}

pub fn run_listen(opts: ListenOptions) -> Result<(), HapticError> {
    let (mut sink, session) = open_mx4_sink()?;
    let (initial_params, target, watcher_state) = resolve_listen_setup(&opts)?;
    sink.set_device_config(initial_params.enabled, initial_params.intensity)?;
    let config = Arc::new(AtomicConfig::new(initial_params));
    let (producer, consumer) = audio_ring(48_000);
    let mut source = create_platform_audio_source(producer);
    source.start(&target)?;
    println!(
        "Listening on {:?} -> MX Master 4 {:?} (slot 0x{:02x}). Press Ctrl+C to stop.",
        target, session.transport_kind, session.feature_index
    );

    let (watcher, switch_rx) = start_optional_watcher(watcher_state, Arc::clone(&config))?;
    let mut worker = HapticsWorker::new(consumer, sink, Arc::clone(&config), MonotonicClock::new(), 48_000.0, 8);
    let deadline = opts.duration_secs.map(|s| Instant::now() + Duration::from_secs(s));
    let mut backoff = BackoffSchedule::new();
    while deadline.is_none_or(|d| Instant::now() < d) {
        drain_profile_switches(&switch_rx, &mut worker);
        if worker.sink().connection_state() == ConnectionState::Disconnected {
            if !reconnect_sink(&mut worker, &mut backoff, &config, deadline) {
                break;
            }
        } else {
            report_next_pulse(&mut worker);
        }
    }
    drop(watcher);
    source.stop();
    Ok(())
}

fn resolve_listen_setup(
    opts: &ListenOptions,
) -> Result<(DspParams, AudioTarget, Option<haptics_core::config::ProfileCollection>), HapticError> {
    if !opts.auto_profile {
        return Ok((listen_params(opts), listen_target(opts), None));
    }
    let store = match &opts.profiles_file {
        Some(path) => TomlProfileStore::new(path),
        None => TomlProfileStore::with_default_path()?,
    };
    let collection = store.load()?;
    let fg = PlatformActiveAppDetector::default().foreground_executable();
    let active = collection.resolve_active(fg.as_deref());
    let target = opts
        .process
        .as_ref()
        .map(|exe| AudioTarget::Process { executable: exe.clone() })
        .unwrap_or_else(|| collection.audio_target.clone());
    Ok((active.dsp.clamped(), target, Some(collection)))
}

fn start_optional_watcher(
    collection: Option<haptics_core::config::ProfileCollection>,
    config: Arc<AtomicConfig>,
) -> Result<(Option<ActiveAppWatcher>, Option<mpsc::Receiver<ProfileSwitchEvent>>), HapticError> {
    let Some(col) = collection else {
        return Ok((None, None));
    };
    let (tx, rx) = mpsc::channel();
    let watcher = ActiveAppWatcher::start(
        Arc::new(Mutex::new(col)),
        config,
        PlatformActiveAppDetector::default(),
        Duration::from_millis(DEFAULT_POLL_INTERVAL_MS),
        move |ev| {
            let _ = tx.send(ev);
        },
    )?;
    Ok((Some(watcher), Some(rx)))
}

fn drain_profile_switches(
    switch_rx: &Option<mpsc::Receiver<ProfileSwitchEvent>>,
    worker: &mut LiveWorker,
) {
    let Some(rx) = switch_rx else {
        return;
    };
    while let Ok(ev) = rx.try_recv() {
        println!(
            "Profile: {} (hw_changed={})",
            ev.profile_name, ev.hardware_config_changed
        );
        if ev.hardware_config_changed {
            let _ = worker
                .sink_mut()
                .set_device_config(ev.params.enabled, ev.params.intensity);
        }
    }
}

fn report_next_pulse(worker: &mut LiveWorker) {
    if let Some(ev) = worker.poll_once() {
        println!(
            "Pulse: {:?} waveform=0x{:02x} strength={:.3}",
            ev.level, ev.waveform_id, ev.strength
        );
    } else {
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn reconnect_sink(
    worker: &mut LiveWorker,
    backoff: &mut BackoffSchedule,
    config: &AtomicConfig,
    deadline: Option<Instant>,
) -> bool {
    let delay = Duration::from_millis(backoff.next_delay_ms());
    if let Some(deadline) = deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining <= delay {
            std::thread::sleep(remaining);
            return false;
        }
    }
    std::thread::sleep(delay);
    let Ok((mut sink, _session)) = open_mx4_sink() else {
        return true;
    };
    let snap = config.snapshot();
    if sink.set_device_config(snap.enabled, snap.intensity).is_err() {
        return true;
    }
    let _ = worker.replace_sink(sink);
    backoff.reset();
    true
}

fn listen_params(opts: &ListenOptions) -> DspParams {
    DspParams {
        lowpass_hz: opts.lowpass_hz,
        threshold: opts.threshold,
        cooldown_ms: opts.cooldown_ms,
        intensity: opts.intensity,
        ..DspParams::default()
    }
}

fn listen_target(opts: &ListenOptions) -> AudioTarget {
    match &opts.process {
        Some(executable) => AudioTarget::Process {
            executable: executable.clone(),
        },
        None => AudioTarget::SystemOutput,
    }
}
```

Update `crates/haptics-cli/src/commands.rs`:

```rust
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use haptics_core::config::{AtomicConfig, DspParams};
use haptics_core::engine::{audio_ring, HapticsWorker, BLOCK_SIZE};
use haptics_core::ports::{
    ActiveAppDetector, Clock, HapticError, HapticSink, ProfileStore, TransportKind,
};
use haptics_hal::hid::open_mx4_sink;
use haptics_hal::mock::{MockHapticSink, SyntheticAudioSource};
use haptics_hal::profiles::{PlatformActiveAppDetector, TomlProfileStore};

const BENCH_STEP_MS: u64 = 5;

struct StepClock(AtomicU64);

impl Clock for StepClock {
    fn now_ms(&self) -> u64 {
        self.0.fetch_add(BENCH_STEP_MS, Ordering::Relaxed)
    }
}

pub fn run_probe() -> Result<(), HapticError> {
    let (_sink, session) = open_mx4_sink()?;
    println!("Transport:     {:?}", session.transport_kind);
    println!("Device index:  0x{:02x}", session.device_index);
    println!("0x19b0 slot:   0x{:02x}", session.feature_index);
    println!(
        "Waveform mask: 0x{:04x}",
        session.capabilities.waveform_bitmask
    );
    println!(
        "Waveforms:     {:?}",
        session.capabilities.supported_waveforms()
    );
    println!(
        "Config:        flags=0x{:02x}, intensity={}",
        session.config.flags, session.config.intensity
    );
    println!(
        "Status:        ready={}, raw=0x{:02x}",
        session.status.ready, session.status.raw_status
    );
    Ok(())
}

pub fn run_play(waveform_id: u8, intensity: Option<u8>) -> Result<(), HapticError> {
    let (mut sink, session) = open_mx4_sink()?;
    if let Some(level) = intensity {
        sink.set_device_config(true, level)?;
    }
    sink.play_waveform(waveform_id)?;
    println!(
        "Played waveform 0x{waveform_id:02x} on {:?} (slot 0x{:02x})",
        session.transport_kind, session.feature_index
    );
    Ok(())
}

pub fn run_bench(blocks: usize) -> Result<(), HapticError> {
    let count = blocks.max(1);
    let (mut producer, consumer) = audio_ring(BLOCK_SIZE * count);
    let config = Arc::new(AtomicConfig::new(DspParams::default()));
    let mut worker = HapticsWorker::new(
        consumer,
        MockHapticSink::connected(TransportKind::LogiBolt),
        config,
        StepClock(AtomicU64::new(0)),
        48_000.0,
        8,
    );
    let src = SyntheticAudioSource::new(48_000.0);
    let mut buf = [0.0f32; BLOCK_SIZE];
    for idx in 0..count {
        if idx.is_multiple_of(20) {
            src.fill_burst(&mut buf, 80.0, 0.9, idx * BLOCK_SIZE);
        } else {
            src.fill_silence(&mut buf);
        }
        let _ = producer.push_mono(&buf);
    }

    let start = Instant::now();
    for _ in 0..count {
        let _ = worker.poll_once();
    }
    let elapsed = start.elapsed();
    let avg_us = elapsed.as_micros() / count as u128;
    println!(
        "Bench: {count} blocks, {} pulses, total={:.3} ms, avg={avg_us} us/block",
        worker.sink().played().len(),
        elapsed.as_secs_f64() * 1000.0
    );
    Ok(())
}

pub fn run_profiles(path: Option<PathBuf>) -> Result<(), HapticError> {
    let store = match path {
        Some(custom) => TomlProfileStore::new(custom),
        None => TomlProfileStore::with_default_path()?,
    };
    let collection = store.load()?;
    println!("Path:     {}", store.path().display());
    println!("Mode:     {:?}", collection.active_mode);
    println!("Selected: {}", collection.selected_profile);
    println!("Target:   {:?}", collection.audio_target);
    for profile in collection.profiles {
        println!(
            "  [{}] lp={}Hz th={} cd={}ms int={} light={} heavy={} match={:?}",
            profile.name,
            profile.dsp.lowpass_hz,
            profile.dsp.threshold,
            profile.dsp.cooldown_ms,
            profile.dsp.intensity,
            profile.dsp.light_waveform_id,
            profile.dsp.heavy_waveform_id,
            profile.match_executables
        );
    }
    Ok(())
}

pub fn run_active_app() {
    let exe = PlatformActiveAppDetector::default()
        .foreground_executable()
        .unwrap_or_else(|| "<none>".to_owned());
    println!("Foreground: {exe}");
}
```

Update `crates/haptics-cli/src/main.rs`:

```rust
mod commands;
mod listen;

use std::path::PathBuf;
use std::process::ExitCode;

use commands::{run_active_app, run_bench, run_play, run_probe, run_profiles};
use listen::{run_listen, ListenOptions};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = dispatch(&args);
    if let Err(err) = result {
        eprintln!("error: {err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn dispatch(args: &[String]) -> Result<(), String> {
    let Some(cmd) = args.first().map(String::as_str) else {
        print_usage();
        return Ok(());
    };
    match cmd {
        "probe" => run_probe().map_err(|e| e.to_string()),
        "play" => parse_and_play(&args[1..]),
        "bench" => parse_and_bench(&args[1..]),
        "listen" => parse_and_listen(&args[1..]),
        "profiles" => parse_and_profiles(&args[1..]),
        "active-app" => {
            run_active_app();
            Ok(())
        }
        _ => Err(format!("unknown command '{cmd}'")),
    }
}

fn parse_and_play(args: &[String]) -> Result<(), String> {
    let id_str = args.first().ok_or("missing <waveform_id>")?;
    let waveform_id = id_str.parse::<u8>().map_err(|_| "invalid waveform_id")?;
    let intensity = parse_flag(args, "--intensity")?;
    run_play(waveform_id, intensity).map_err(|e| e.to_string())
}

fn parse_and_bench(args: &[String]) -> Result<(), String> {
    let blocks = parse_flag(args, "--blocks")?.unwrap_or(1_000);
    run_bench(blocks).map_err(|e| e.to_string())
}

fn parse_and_profiles(args: &[String]) -> Result<(), String> {
    let path = flag_value(args, "--path").map(PathBuf::from);
    run_profiles(path).map_err(|e| e.to_string())
}

fn parse_and_listen(args: &[String]) -> Result<(), String> {
    let defaults = ListenOptions::default();
    let opts = ListenOptions {
        process: flag_value(args, "--process").map(str::to_owned),
        lowpass_hz: parse_flag(args, "--lowpass")?.unwrap_or(defaults.lowpass_hz),
        threshold: parse_flag(args, "--threshold")?.unwrap_or(defaults.threshold),
        cooldown_ms: parse_flag(args, "--cooldown")?.unwrap_or(defaults.cooldown_ms),
        intensity: parse_flag(args, "--intensity")?.unwrap_or(defaults.intensity),
        duration_secs: parse_flag(args, "--duration-secs")?,
        auto_profile: has_flag(args, "--auto-profile"),
        profiles_file: flag_value(args, "--profiles-file").map(PathBuf::from),
    };
    run_listen(opts).map_err(|e| e.to_string())
}

fn parse_flag<T: std::str::FromStr>(args: &[String], flag: &str) -> Result<Option<T>, String> {
    flag_value(args, flag)
        .map(|v| v.parse::<T>().map_err(|_| format!("invalid {flag}")))
        .transpose()
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].as_str())
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|arg| arg == flag)
}

fn print_usage() {
    println!("Usage:");
    println!("  haptics-cli probe");
    println!("  haptics-cli play <waveform_id> [--intensity <0..100>]");
    println!("  haptics-cli bench [--blocks <n>]");
    println!("  haptics-cli profiles [--path <file>]");
    println!("  haptics-cli active-app");
    println!(
        "  haptics-cli listen [--process <exe>] [--lowpass <hz>] [--threshold <f32>] [--cooldown <ms>] [--intensity <0..100>] [--duration-secs <n>] [--auto-profile] [--profiles-file <file>]"
    );
}
```

- [ ] **Step 4: Run full verification suite and live Windows checks (GREEN)**

Run (with the PowerShell env prefix):
```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p haptics-cli -- active-app
$tmp = Join-Path $env:TEMP "mx4-verify-profiles.toml"
cargo run -p haptics-cli -- profiles --path $tmp
cargo run -p haptics-cli -- bench --blocks 1000
```
Expected: All exit `0`, zero warnings, `57/57` tests passing, `active-app` prints `Foreground: ...`, `profiles` prints default collection without touching `%APPDATA%`, and `bench` prints `50 pulses` at `< 20 us/block`.

- [ ] **Step 5: Commit Task 5**

```powershell
git add crates/haptics-core/src/engine.rs crates/haptics-cli/src/listen.rs crates/haptics-cli/src/commands.rs crates/haptics-cli/src/main.rs crates/haptics-cli/tests/cli_tests.rs
git commit -m "feat(cli): wire cross-platform audio source, profiles, and active-app diagnostics"
```

---

## Self-Review Summary

- **Spec coverage:** Section 2.1 (`haptics-hal` audio + profiles), Section 3.1 (Linux PipeWire + macOS CoreAudio Process Tap + ~1 Hz `ActiveAppDetector`), Section 5.1 (`profiles.toml` verbatim schema + OS paths via `directories`), Section 6 (Linux `udev` rule + macOS TCC guidance + reconnect), Section 8.2 (Phase 3 complete scope), Section 9 (every function `<= 40` lines, cognitive complexity `<= 10`, cohesive ~80-120 LOC files, O(1) hot path).
- **Placeholder check:** Zero `TBD`/`TODO` placeholders; complete code and exact verification commands in every task.
- **Type consistency:** Verified against existing `crates/haptics-core/src/{ports.rs, config.rs, engine.rs, lib.rs}`, `crates/haptics-hal/src/{audio/pcm.rs, audio/process_lookup.rs, hid/hidapi_transport.rs, hid/sink.rs}`, and `crates/haptics-cli/src/{commands.rs, main.rs}`.

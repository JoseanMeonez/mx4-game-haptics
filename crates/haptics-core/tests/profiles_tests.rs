use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use haptics_core::config::{
    AtomicConfig, DspParams, HapticProfile, ProfileCollection, ProfileMode,
};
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

fn named_profile(name: &str, intensity: u8) -> HapticProfile {
    HapticProfile {
        name: name.to_owned(),
        dsp: DspParams {
            intensity,
            ..DspParams::default()
        },
        ..HapticProfile::default()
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
    assert!(collection
        .upsert_profile(HapticProfile {
            name: "   ".to_owned(),
            ..HapticProfile::default()
        })
        .is_err());

    collection
        .set_mode(ProfileMode::Manual, Some("cs2"))
        .expect("manual mode");
    assert_eq!(collection.resolve_active(Some("other.exe")).name, "cs2");
    assert!(collection
        .set_mode(ProfileMode::Manual, Some("nope"))
        .is_err());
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

    collection
        .set_mode(ProfileMode::Manual, Some("cs2"))
        .expect("mode");
    let calls_before = detector.calls();
    let third = switcher.tick(&collection, &detector, &config).expect("ev");
    assert_eq!(third.profile_name, "cs2");
    assert_eq!(detector.calls(), calls_before);
}

#[test]
fn resolve_active_handles_empty_profiles_without_panicking() {
    let collection = ProfileCollection {
        active_mode: ProfileMode::Auto,
        selected_profile: DEFAULT_PROFILE_NAME.to_owned(),
        audio_target: AudioTarget::SystemOutput,
        profiles: Vec::new(),
    };
    assert_eq!(
        collection.resolve_active(Some("cs2.exe")).name,
        DEFAULT_PROFILE_NAME
    );
}

#[test]
fn ensure_default_trims_and_deduplicates_profile_names() {
    let mut collection = ProfileCollection {
        active_mode: ProfileMode::Auto,
        selected_profile: "cs2".to_owned(),
        audio_target: AudioTarget::SystemOutput,
        profiles: vec![
            named_profile(" cs2 ", 60),
            named_profile("cs2", 80),
            named_profile("   ", 75),
            named_profile(" default ", 75),
        ],
    };
    collection.ensure_default();
    assert_eq!(collection.profiles.len(), 2);
    assert_eq!(collection.profiles[0].name, "cs2");
    assert_eq!(collection.profiles[0].dsp.intensity, 60);
    assert_eq!(collection.profiles[1].name, DEFAULT_PROFILE_NAME);
    assert!(collection.profiles.iter().all(|p| !p.name.is_empty()));
    assert_eq!(
        collection.find_profile("cs2").expect("cs2").dsp.intensity,
        60
    );
    assert_eq!(collection.selected_profile, "cs2");
}

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use haptics_core::config::{DspParams, HapticProfile, ProfileCollection, ProfileMode};
use haptics_core::ports::{AudioTarget, ProfileStore};
use haptics_core::profiles::DEFAULT_PROFILE_NAME;
use haptics_hal::profiles::{
    default_profiles_path, parse_profiles_toml, serialize_profiles_toml, TomlProfileStore,
    CONFIG_DIR_NAME, PROFILES_FILE_NAME,
};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

fn temp_profiles_path(label: &str) -> PathBuf {
    let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir()
        .join(format!("mx4-haptics-{label}-{}-{id}", std::process::id()))
        .join(PROFILES_FILE_NAME)
}

const NON_FINITE_TOML: &str = r#"
active_mode = "auto"
selected_profile = "default"
audio_target = { kind = "system" }

[profiles.default]
lowpass_hz = nan
threshold = inf
heavy_threshold_multiplier = -inf
"#;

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
    assert_eq!(
        store.load().expect("missing returns default"),
        ProfileCollection::default()
    );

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
    assert_eq!(
        wild.dsp.light_waveform_id,
        DspParams::default().light_waveform_id
    );
}

#[test]
fn parses_and_serializes_character_params() {
    let raw = r#"
active_mode = "auto"
selected_profile = "default"
audio_target = { kind = "system" }

[profiles.default]
character_enabled = true
sharp_waveform_id = 0
damp_waveform_id = 12
sustained_waveform_id = 14
sharp_max_ratio = 0.25
sustain_min_ratio = 0.55
tail_sustain_ratio = 0.7
tail_hold_ms = 40
sustain_lockout_ms = 400
"#;
    let col = parse_profiles_toml(raw).expect("parse character params");
    let dsp = &col.find_profile("default").expect("default").dsp;
    assert!(dsp.character.enabled);
    assert_eq!(dsp.character.sharp_waveform_id, 0);
    assert_eq!(dsp.character.damp_waveform_id, 12);
    assert_eq!(dsp.character.sustained_waveform_id, 14);
    assert!((dsp.character.sharp_max_ratio - 0.25).abs() < f32::EPSILON);
    assert!((dsp.character.sustain_min_ratio - 0.55).abs() < f32::EPSILON);
    assert!((dsp.character.tail_sustain_ratio - 0.7).abs() < f32::EPSILON);
    assert_eq!(dsp.character.tail_hold_ms, 40);
    assert_eq!(dsp.character.sustain_lockout_ms, 400);

    let serialized = serialize_profiles_toml(&col).expect("serialize");
    let round = parse_profiles_toml(&serialized).expect("reparse");
    assert_eq!(
        round
            .find_profile("default")
            .expect("default")
            .dsp
            .character,
        dsp.character
    );
}

#[test]
fn invalid_toml_returns_storage_error_and_default_path_matches_spec() {
    assert!(parse_profiles_toml("not = [valid toml").is_err());
    let default_path = default_profiles_path().expect("default path");
    assert!(default_path.ends_with(PathBuf::from(CONFIG_DIR_NAME).join(PROFILES_FILE_NAME)));
}

#[test]
fn rejects_empty_process_target_and_duplicate_trimmed_profile_names() {
    let empty_target = r#"
active_mode = "auto"
selected_profile = "default"
audio_target = { kind = "process", executable = "   " }

[profiles.default]
"#;
    assert!(parse_profiles_toml(empty_target).is_err());
    let duplicate = r#"
active_mode = "auto"
selected_profile = "default"
audio_target = { kind = "system" }

[profiles.cs2]
intensity = 80

[profiles." cs2 "]
intensity = 90
"#;
    assert!(parse_profiles_toml(duplicate).is_err());
    let mut empty_name = ProfileCollection::default();
    empty_name.profiles.push(HapticProfile {
        name: "   ".to_owned(),
        ..HapticProfile::default()
    });
    assert!(serialize_profiles_toml(&empty_name).is_err());
    let empty_process = ProfileCollection {
        audio_target: AudioTarget::Process {
            executable: "   ".to_owned(),
        },
        ..ProfileCollection::default()
    };
    assert!(serialize_profiles_toml(&empty_process).is_err());
}

#[test]
fn clamps_non_finite_toml_floats_and_overwrites_atomically() {
    let col = parse_profiles_toml(NON_FINITE_TOML).expect("parse non-finite floats");
    let profile = col.find_profile(DEFAULT_PROFILE_NAME).expect("default");
    let defaults = DspParams::default();
    assert_eq!(profile.dsp.lowpass_hz, defaults.lowpass_hz);
    assert_eq!(profile.dsp.threshold, defaults.threshold);
    assert_eq!(
        profile.dsp.heavy_threshold_multiplier,
        defaults.heavy_threshold_multiplier
    );

    let path = temp_profiles_path("atomic-overwrite");
    let store = TomlProfileStore::new(&path);
    store
        .save(&ProfileCollection::default())
        .expect("first save");
    let mut second = ProfileCollection::default();
    second
        .upsert_profile(HapticProfile {
            name: "second".to_owned(),
            ..HapticProfile::default()
        })
        .expect("upsert second");
    second.selected_profile = "second".to_owned();
    store.save(&second).expect("second save overwrites");
    assert_eq!(store.load().expect("reload"), second);
    let parent = path.parent().expect("parent");
    let has_tmp = fs::read_dir(parent).expect("read dir").any(|entry| {
        entry
            .expect("entry")
            .file_name()
            .to_string_lossy()
            .ends_with(".tmp")
    });
    assert!(!has_tmp);
    let _ = fs::remove_dir_all(parent);
}

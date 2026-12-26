use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use haptics_core::config::{AtomicConfig, DspParams, HapticProfile, ProfileCollection};
use haptics_core::ports::ActiveAppDetector;
use haptics_core::profiles::DEFAULT_PROFILE_NAME;
use haptics_hal::profiles::{
    executable_from_path_str, executable_from_proc_comm, executable_from_proc_exe,
    ActiveAppWatcher, PlatformActiveAppDetector,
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

#[test]
fn proc_exe_strips_deleted_suffix_and_normalizes() {
    assert_eq!(
        executable_from_proc_exe("/games/CS2 (deleted)"),
        Some("cs2".to_owned())
    );
    assert_eq!(
        executable_from_proc_exe("/games/cs2"),
        Some("cs2".to_owned())
    );
    assert_eq!(executable_from_proc_exe("   (deleted)"), None);
}

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use haptics_core::config::DspParams;
use haptics_core::engine::AudioProducer;
use haptics_core::ports::{
    ActiveAppDetector, AudioSource, AudioTarget, ConnectionState, HapticError, HapticSink,
    ProfileStore, TransportKind,
};
use haptics_hal::profiles::TomlProfileStore;
use mx4_desktop::controller::DesktopController;
use mx4_desktop::state::{AudioTargetDto, LiveParamsDto, ProfileDto, ProfileModeDto};
use mx4_desktop::worker::{ConnectedBackend, EngineBackend};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_store_path(label: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir()
        .join(format!("mx4-desktop-{label}-{}-{seq}", std::process::id()))
        .join("profiles.toml")
}

struct FakeAudio;

impl AudioSource for FakeAudio {
    fn start(&mut self, _target: &AudioTarget) -> Result<(), HapticError> {
        Ok(())
    }

    fn stop(&mut self) {}
}

struct RecordingSink {
    connected: bool,
    played: Arc<Mutex<Vec<u8>>>,
    configs: Arc<Mutex<Vec<(bool, u8)>>>,
}

impl HapticSink for RecordingSink {
    fn play_waveform(&mut self, waveform_id: u8) -> Result<(), HapticError> {
        if !self.connected {
            return Err(HapticError::Disconnected);
        }
        self.played.lock().expect("lock").push(waveform_id);
        Ok(())
    }

    fn drain_rx(&mut self) {}

    fn set_device_config(&mut self, enabled: bool, intensity: u8) -> Result<(), HapticError> {
        if !self.connected {
            return Err(HapticError::Disconnected);
        }
        self.configs
            .lock()
            .expect("lock")
            .push((enabled, intensity));
        Ok(())
    }

    fn connection_state(&self) -> ConnectionState {
        if self.connected {
            ConnectionState::Connected(TransportKind::LogiBolt)
        } else {
            ConnectionState::Disconnected
        }
    }
}

struct FakeBackend {
    connected: bool,
    played: Arc<Mutex<Vec<u8>>>,
    configs: Arc<Mutex<Vec<(bool, u8)>>>,
}

impl FakeBackend {
    fn new(connected: bool) -> Self {
        Self {
            connected,
            played: Arc::new(Mutex::new(Vec::new())),
            configs: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl EngineBackend for FakeBackend {
    fn connect(&mut self) -> Result<ConnectedBackend, HapticError> {
        if !self.connected {
            return Err(HapticError::Disconnected);
        }
        Ok(ConnectedBackend {
            sink: Box::new(RecordingSink {
                connected: true,
                played: Arc::clone(&self.played),
                configs: Arc::clone(&self.configs),
            }),
            transport: TransportKind::LogiBolt,
            waveforms: vec![0, 1, 4],
            warning: None,
        })
    }

    fn create_audio_source(&mut self, _producer: AudioProducer) -> Box<dyn AudioSource + Send> {
        Box::new(FakeAudio)
    }

    fn list_audio_processes(&self) -> (bool, Vec<String>) {
        (true, vec!["cs2.exe".to_owned()])
    }

    fn permission_warning(&self) -> Option<String> {
        None
    }
}

struct StaticDetector(Option<String>);

impl ActiveAppDetector for StaticDetector {
    fn foreground_executable(&self) -> Option<String> {
        self.0.clone()
    }
}

#[test]
fn status_and_live_params_only_sync_hardware_on_enabled_or_intensity_change() {
    let path = temp_store_path("live-params");
    let backend = FakeBackend::new(true);
    let configs = Arc::clone(&backend.configs);
    let ctrl = DesktopController::new(
        Box::new(TomlProfileStore::new(&path)),
        Box::new(backend),
        StaticDetector(None),
        Duration::from_secs(10),
        Arc::new(|| {}),
    )
    .expect("create controller");

    std::thread::sleep(Duration::from_millis(60));
    configs.lock().expect("lock").clear();
    let mut dto = LiveParamsDto::from(DspParams::default());
    dto.lowpass_hz = 135.0;
    dto.threshold = 0.25;
    ctrl.update_live_params(dto).expect("dsp-only update");
    std::thread::sleep(Duration::from_millis(40));
    assert!(configs.lock().expect("lock").is_empty());

    dto.intensity = 82;
    ctrl.update_live_params(dto).expect("intensity update");
    std::thread::sleep(Duration::from_millis(40));
    assert_eq!(*configs.lock().expect("lock"), vec![(true, 82)]);
    ctrl.shutdown();
    let _ = fs::remove_dir_all(path.parent().expect("parent"));
}

#[test]
fn test_waveform_dispatches_single_pulse_and_reports_disconnect() {
    let path_ok = temp_store_path("pulse-ok");
    let backend = FakeBackend::new(true);
    let played = Arc::clone(&backend.played);
    let ctrl = DesktopController::new(
        Box::new(TomlProfileStore::new(&path_ok)),
        Box::new(backend),
        StaticDetector(None),
        Duration::from_secs(10),
        Arc::new(|| {}),
    )
    .expect("create controller");
    std::thread::sleep(Duration::from_millis(60));
    ctrl.test_waveform(4).expect("play waveform 4");
    assert_eq!(*played.lock().expect("lock"), vec![4]);
    ctrl.shutdown();
    let _ = fs::remove_dir_all(path_ok.parent().expect("parent"));

    let path_off = temp_store_path("pulse-off");
    let ctrl_off = DesktopController::new(
        Box::new(TomlProfileStore::new(&path_off)),
        Box::new(FakeBackend::new(false)),
        StaticDetector(None),
        Duration::from_secs(10),
        Arc::new(|| {}),
    )
    .expect("create disconnected controller");
    assert!(ctrl_off.test_waveform(4).is_err());
    ctrl_off.shutdown();
    let _ = fs::remove_dir_all(path_off.parent().expect("parent"));
}

#[test]
fn profile_crud_and_mode_switch_persist_to_toml_and_emit_status_events() {
    let path = temp_store_path("crud");
    let events = Arc::new(AtomicUsize::new(0));
    let events_cb = Arc::clone(&events);
    let ctrl = DesktopController::new(
        Box::new(TomlProfileStore::new(&path)),
        Box::new(FakeBackend::new(true)),
        StaticDetector(Some("cs2.exe".to_owned())),
        Duration::from_secs(10),
        Arc::new(move || {
            events_cb.fetch_add(1, Ordering::Relaxed);
        }),
    )
    .expect("create controller");

    let custom = ProfileDto {
        name: "cs2".to_owned(),
        match_executables: vec!["cs2.exe".to_owned()],
        dsp: LiveParamsDto {
            intensity: 91,
            ..LiveParamsDto::from(DspParams::default())
        },
    };
    ctrl.save_profile(custom).expect("save cs2");
    ctrl.set_profile_mode(ProfileModeDto::Manual, Some("cs2".to_owned()))
        .expect("manual mode");
    assert!(ctrl.delete_profile("default".to_owned()).is_err());
    assert!(events.load(Ordering::Relaxed) >= 2);
    ctrl.shutdown();

    let reloaded = TomlProfileStore::new(&path).load().expect("reload");
    assert_eq!(reloaded.selected_profile, "cs2");
    assert_eq!(reloaded.find_profile("cs2").expect("cs2").dsp.intensity, 91);
    let _ = fs::remove_dir_all(path.parent().expect("parent"));
}

#[test]
fn set_audio_target_persists_and_shutdown_is_idempotent() {
    let path = temp_store_path("audio-target");
    let ctrl = DesktopController::new(
        Box::new(TomlProfileStore::new(&path)),
        Box::new(FakeBackend::new(true)),
        StaticDetector(None),
        Duration::from_secs(10),
        Arc::new(|| {}),
    )
    .expect("create controller");

    let targets = ctrl.list_audio_targets();
    assert!(targets.process_selection_supported);
    assert_eq!(targets.processes, vec!["cs2.exe"]);
    let target = AudioTargetDto::Process {
        executable: "cs2.exe".to_owned(),
    };
    ctrl.set_audio_target(target.clone()).expect("set target");
    assert_eq!(ctrl.status().audio_target, target);
    ctrl.shutdown();
    ctrl.shutdown();
    let _ = fs::remove_dir_all(path.parent().expect("parent"));
}

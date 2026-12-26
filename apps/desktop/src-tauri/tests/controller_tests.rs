use core::f32::consts::TAU;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use haptics_core::config::DspParams;
use haptics_core::engine::{AudioProducer, BLOCK_SIZE};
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

#[test]
fn watcher_does_not_clobber_live_tweaks_or_pause_after_profile_switch() {
    let path = temp_store_path("watcher-live");
    let ctrl = DesktopController::new(
        Box::new(TomlProfileStore::new(&path)),
        Box::new(FakeBackend::new(true)),
        StaticDetector(None),
        Duration::from_millis(50),
        Arc::new(|| {}),
    )
    .expect("create controller");
    let custom = ProfileDto {
        name: "cs2".to_owned(),
        match_executables: vec!["cs2.exe".to_owned()],
        dsp: LiveParamsDto {
            intensity: 90,
            ..LiveParamsDto::from(DspParams::default())
        },
    };
    ctrl.save_profile(custom).expect("save cs2");
    ctrl.set_profile_mode(ProfileModeDto::Manual, Some("cs2".to_owned()))
        .expect("manual mode");
    let mut tweak = LiveParamsDto::from(DspParams::default());
    tweak.intensity = 40;
    tweak.enabled = false;
    ctrl.update_live_params(tweak).expect("live tweak");
    std::thread::sleep(Duration::from_millis(150));
    let snapshot = ctrl.status();
    assert_eq!(snapshot.live_params.intensity, 40);
    assert!(!snapshot.live_params.enabled);
    ctrl.shutdown();
    let _ = fs::remove_dir_all(path.parent().expect("parent"));
}

struct WarningState {
    attempts: usize,
    permission: Option<String>,
}

struct CountingAudio {
    stops: Arc<AtomicUsize>,
}

impl AudioSource for CountingAudio {
    fn start(&mut self, _target: &AudioTarget) -> Result<(), HapticError> {
        Ok(())
    }

    fn stop(&mut self) {
        self.stops.fetch_add(1, Ordering::Relaxed);
    }
}

struct WarningBackend {
    state: Arc<Mutex<WarningState>>,
    audio_stops: Arc<AtomicUsize>,
}

impl EngineBackend for WarningBackend {
    fn connect(&mut self) -> Result<ConnectedBackend, HapticError> {
        let attempt = {
            let mut state = self
                .state
                .lock()
                .map_err(|_| HapticError::DeviceIo("warning lock poisoned".to_owned()))?;
            state.attempts += 1;
            state.attempts
        };
        if attempt == 1 {
            return Err(HapticError::PermissionDenied("udev hint".to_owned()));
        }
        Ok(ConnectedBackend {
            sink: Box::new(RecordingSink {
                connected: true,
                played: Arc::new(Mutex::new(Vec::new())),
                configs: Arc::new(Mutex::new(Vec::new())),
            }),
            transport: TransportKind::LogiBolt,
            waveforms: vec![0, 1, 4],
            warning: None,
        })
    }

    fn create_audio_source(&mut self, _producer: AudioProducer) -> Box<dyn AudioSource + Send> {
        Box::new(CountingAudio {
            stops: Arc::clone(&self.audio_stops),
        })
    }

    fn list_audio_processes(&self) -> (bool, Vec<String>) {
        (false, Vec::new())
    }

    fn permission_warning(&self) -> Option<String> {
        self.state
            .lock()
            .ok()
            .and_then(|state| state.permission.clone())
    }
}

struct WarningHarness {
    ctrl: DesktopController,
    state: Arc<Mutex<WarningState>>,
    audio_stops: Arc<AtomicUsize>,
    path: PathBuf,
}

fn warning_harness() -> WarningHarness {
    let path = temp_store_path("warnings");
    let state = Arc::new(Mutex::new(WarningState {
        attempts: 0,
        permission: None,
    }));
    let audio_stops = Arc::new(AtomicUsize::new(0));
    let backend = WarningBackend {
        state: Arc::clone(&state),
        audio_stops: Arc::clone(&audio_stops),
    };
    let ctrl = DesktopController::new(
        Box::new(TomlProfileStore::new(&path)),
        Box::new(backend),
        StaticDetector(None),
        Duration::from_secs(10),
        Arc::new(|| {}),
    )
    .expect("create warning controller");
    WarningHarness {
        ctrl,
        state,
        audio_stops,
        path,
    }
}

fn wait_until(timeout: Duration, mut predicate: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if predicate() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    predicate()
}

#[test]
fn warnings_clear_on_reconnect_and_live_permission_toggle() {
    let harness = warning_harness();
    let ctrl = &harness.ctrl;
    assert!(wait_until(Duration::from_millis(300), || {
        ctrl.status()
            .permission_warning
            .as_deref()
            .is_some_and(|msg| msg.contains("udev hint"))
    }));
    assert!(wait_until(Duration::from_secs(2), || {
        ctrl.status().permission_warning.is_none()
    }));
    harness.state.lock().expect("lock").permission = Some("tcc".to_owned());
    assert!(wait_until(Duration::from_millis(300), || {
        ctrl.status().permission_warning.as_deref() == Some("tcc")
    }));
    harness.state.lock().expect("lock").permission = None;
    assert!(wait_until(Duration::from_millis(300), || {
        ctrl.status().permission_warning.is_none()
    }));
    assert_eq!(harness.audio_stops.load(Ordering::Relaxed), 0);
    ctrl.shutdown();
    let _ = fs::remove_dir_all(harness.path.parent().expect("parent"));
}

struct BacklogBackend {
    played: Arc<Mutex<Vec<u8>>>,
    producer: Arc<Mutex<Option<AudioProducer>>>,
}

struct NoopAudio;

impl AudioSource for NoopAudio {
    fn start(&mut self, _target: &AudioTarget) -> Result<(), HapticError> {
        Ok(())
    }

    fn stop(&mut self) {}
}

impl EngineBackend for BacklogBackend {
    fn connect(&mut self) -> Result<ConnectedBackend, HapticError> {
        Ok(ConnectedBackend {
            sink: Box::new(RecordingSink {
                connected: true,
                played: Arc::clone(&self.played),
                configs: Arc::new(Mutex::new(Vec::new())),
            }),
            transport: TransportKind::LogiBolt,
            waveforms: vec![0, 1, 4],
            warning: None,
        })
    }

    fn create_audio_source(&mut self, producer: AudioProducer) -> Box<dyn AudioSource + Send> {
        if let Ok(mut slot) = self.producer.lock() {
            *slot = Some(producer);
        }
        Box::new(NoopAudio)
    }

    fn list_audio_processes(&self) -> (bool, Vec<String>) {
        (false, Vec::new())
    }

    fn permission_warning(&self) -> Option<String> {
        None
    }
}

fn push_silent_backlog(producer: &mut AudioProducer) {
    let silence = [0.0f32; BLOCK_SIZE];
    for _ in 0..10 {
        assert_eq!(producer.push_mono(&silence), 0);
    }
    let burst: Vec<f32> = (0..BLOCK_SIZE * 2)
        .map(|i| (TAU * 80.0 * i as f32 / 48_000.0).sin())
        .collect();
    assert_eq!(producer.push_mono(&burst), 0);
}

fn wait_for_pulse(played: &Arc<Mutex<Vec<u8>>>, timeout: Duration) -> Option<Duration> {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if !played.lock().expect("lock").is_empty() {
            return Some(start.elapsed());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    None
}

#[test]
fn worker_drains_multi_block_backlog_without_sleeping_between_blocks() {
    let path = temp_store_path("backlog");
    let played = Arc::new(Mutex::new(Vec::new()));
    let producer_slot = Arc::new(Mutex::new(None));
    let backend = BacklogBackend {
        played: Arc::clone(&played),
        producer: Arc::clone(&producer_slot),
    };
    let ctrl = DesktopController::new(
        Box::new(TomlProfileStore::new(&path)),
        Box::new(backend),
        StaticDetector(None),
        Duration::from_secs(10),
        Arc::new(|| {}),
    )
    .expect("create controller");
    std::thread::sleep(Duration::from_millis(60));

    let mut producer = producer_slot
        .lock()
        .expect("lock")
        .take()
        .expect("audio producer");
    push_silent_backlog(&mut producer);
    let elapsed = wait_for_pulse(&played, Duration::from_millis(500)).expect("pulse did not fire");
    assert!(
        elapsed < Duration::from_millis(50),
        "pulse took {elapsed:?}"
    );
    ctrl.shutdown();
    let _ = fs::remove_dir_all(path.parent().expect("parent"));
}

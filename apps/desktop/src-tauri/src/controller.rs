use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::Duration;

use haptics_core::config::{
    AtomicConfig, ConfigChange, DspParams, HapticProfile, ProfileCollection, ProfileMode,
};
use haptics_core::ports::{ActiveAppDetector, AudioTarget, HapticError, ProfileStore};
use haptics_core::profiles::{ProfileSwitcher, DEFAULT_PROFILE_NAME};
use haptics_hal::profiles::ActiveAppWatcher;

use crate::state::{
    format_connection, AudioTargetDto, AudioTargetsDto, LiveParamsDto, ProfileDto, ProfileModeDto,
    ProfilesSnapshotDto, StatusSnapshot,
};
use crate::worker::{EngineBackend, EngineRuntime, StatusCallback, WorkerCommand};

/// Tauri-agnostic desktop controller owning profiles, watcher, and single-owner engine runtime.
pub struct DesktopController {
    store: Mutex<Box<dyn ProfileStore + Send>>,
    collection: Arc<Mutex<ProfileCollection>>,
    config: Arc<AtomicConfig>,
    runtime: EngineRuntime,
    watcher: Mutex<Option<ActiveAppWatcher>>,
    switcher: Arc<Mutex<ProfileSwitcher>>,
    active_profile: Arc<Mutex<String>>,
    foreground_app: Arc<Mutex<Option<String>>>,
    startup_warning: Mutex<Option<String>>,
    on_status: StatusCallback,
}

struct TrackingDetector<D> {
    inner: D,
    foreground_app: Arc<Mutex<Option<String>>>,
    on_status: StatusCallback,
}

impl<D> TrackingDetector<D> {
    fn cache_foreground(&self, detected: &Option<String>) -> bool {
        let Ok(mut slot) = self.foreground_app.lock() else {
            return false;
        };
        let changed = *slot != *detected;
        *slot = detected.clone();
        changed
    }
}

impl<D: ActiveAppDetector> ActiveAppDetector for TrackingDetector<D> {
    fn foreground_executable(&self) -> Option<String> {
        let detected = self.inner.foreground_executable();
        let changed = self.cache_foreground(&detected);
        if changed {
            (self.on_status)();
        }
        detected
    }
}

struct PreparedState {
    collection: Arc<Mutex<ProfileCollection>>,
    config: Arc<AtomicConfig>,
    switcher: Arc<Mutex<ProfileSwitcher>>,
    active_profile: Arc<Mutex<String>>,
    foreground_app: Arc<Mutex<Option<String>>>,
    audio_target: AudioTarget,
}

fn prepare_state<D: ActiveAppDetector>(
    mut collection: ProfileCollection,
    detector: D,
    on_status: StatusCallback,
) -> (PreparedState, TrackingDetector<D>) {
    collection.ensure_default();
    let foreground_app = Arc::new(Mutex::new(None));
    let detector = TrackingDetector {
        inner: detector,
        foreground_app: Arc::clone(&foreground_app),
        on_status,
    };
    let initial_fg = detector.foreground_executable();
    let resolved = collection.resolve_active(initial_fg.as_deref()).clone();
    let initial_params = resolved.dsp.clamped();
    let mut switcher = ProfileSwitcher::new();
    switcher.sync_external(resolved.name.clone(), initial_params);
    let audio_target = collection.audio_target.clone();
    let prepared = PreparedState {
        collection: Arc::new(Mutex::new(collection)),
        config: Arc::new(AtomicConfig::new(initial_params)),
        switcher: Arc::new(Mutex::new(switcher)),
        active_profile: Arc::new(Mutex::new(resolved.name)),
        foreground_app,
        audio_target,
    };
    (prepared, detector)
}

impl DesktopController {
    pub fn new<D>(
        store: Box<dyn ProfileStore + Send>,
        backend: Box<dyn EngineBackend>,
        detector: D,
        poll_interval: Duration,
        on_status: StatusCallback,
    ) -> Result<Self, HapticError>
    where
        D: ActiveAppDetector + Send + 'static,
    {
        let (collection, startup_warning) = match store.load() {
            Ok(collection) => (collection, None),
            Err(err) => (ProfileCollection::default(), Some(err.to_string())),
        };
        let (prepared, detector) = prepare_state(collection, detector, Arc::clone(&on_status));
        let runtime = EngineRuntime::start(
            backend,
            Arc::clone(&prepared.config),
            prepared.audio_target.clone(),
            Arc::clone(&on_status),
        )?;
        let watcher = start_watcher(
            &prepared,
            detector,
            poll_interval,
            runtime.command_sender(),
            &on_status,
        )?;
        Ok(Self::from_prepared(
            store,
            prepared,
            runtime,
            watcher,
            startup_warning,
            on_status,
        ))
    }

    fn from_prepared(
        store: Box<dyn ProfileStore + Send>,
        prepared: PreparedState,
        runtime: EngineRuntime,
        watcher: ActiveAppWatcher,
        startup_warning: Option<String>,
        on_status: StatusCallback,
    ) -> Self {
        Self {
            store: Mutex::new(store),
            collection: prepared.collection,
            config: prepared.config,
            runtime,
            watcher: Mutex::new(Some(watcher)),
            switcher: prepared.switcher,
            active_profile: prepared.active_profile,
            foreground_app: prepared.foreground_app,
            startup_warning: Mutex::new(startup_warning),
            on_status,
        }
    }

    pub fn set_process_lister(&self, lister: Box<dyn Fn() -> (bool, Vec<String>) + Send>) {
        self.runtime.set_process_lister(lister);
    }

    #[must_use]
    pub fn status(&self) -> StatusSnapshot {
        let rt = self.runtime.snapshot();
        let (connected, transport) = format_connection(rt.connection);
        let (active_mode, audio_target) = self
            .collection
            .lock()
            .map(|col| {
                (
                    ProfileModeDto::from(col.active_mode),
                    AudioTargetDto::from(&col.audio_target),
                )
            })
            .unwrap_or((ProfileModeDto::Auto, AudioTargetDto::System));
        let active_profile = self
            .active_profile
            .lock()
            .map(|name| name.clone())
            .unwrap_or_else(|_| DEFAULT_PROFILE_NAME.to_owned());
        let foreground_app = self
            .foreground_app
            .lock()
            .ok()
            .and_then(|slot| slot.clone());
        let permission_warning = self.effective_warning(rt.warning);
        StatusSnapshot {
            connected,
            transport,
            waveforms: rt.waveforms,
            audio_target,
            active_profile,
            active_mode,
            foreground_app,
            permission_warning,
            live_params: LiveParamsDto::from(self.config.snapshot()),
        }
    }

    pub fn test_waveform(&self, waveform_id: u8) -> Result<(), String> {
        self.runtime.test_waveform(waveform_id)
    }

    pub fn update_live_params(&self, params: LiveParamsDto) -> Result<StatusSnapshot, String> {
        let clamped = params.to_domain();
        let change = {
            let _guard = self.lock_switcher()?;
            self.config.update(clamped)
        };
        self.after_live_change(clamped, change);
        Ok(self.status())
    }

    pub fn toggle_engine(&self) -> Result<StatusSnapshot, String> {
        let (clamped, change) = {
            let _guard = self.lock_switcher()?;
            let mut current = self.config.snapshot();
            current.enabled = !current.enabled;
            let clamped = current.clamped();
            (clamped, self.config.update(clamped))
        };
        self.after_live_change(clamped, change);
        Ok(self.status())
    }

    #[must_use]
    pub fn list_audio_targets(&self) -> AudioTargetsDto {
        let (supported, processes) = self.runtime.process_list();
        let active_target = self
            .collection
            .lock()
            .map(|col| AudioTargetDto::from(&col.audio_target))
            .unwrap_or(AudioTargetDto::System);
        AudioTargetsDto {
            process_selection_supported: supported,
            active_target,
            processes,
        }
    }

    pub fn set_audio_target(&self, target: AudioTargetDto) -> Result<StatusSnapshot, String> {
        let domain_target = AudioTarget::try_from(target)?;
        self.runtime.switch_audio_target(domain_target.clone())?;
        let snapshot = {
            let mut col = self
                .collection
                .lock()
                .map_err(|_| "profile lock poisoned".to_owned())?;
            col.audio_target = domain_target;
            col.clone()
        };
        self.persist(&snapshot)?;
        (self.on_status)();
        Ok(self.status())
    }

    #[must_use]
    pub fn list_profiles(&self) -> ProfilesSnapshotDto {
        self.collection
            .lock()
            .map(|col| ProfilesSnapshotDto::from(&*col))
            .unwrap_or_else(|_| ProfilesSnapshotDto::from(&ProfileCollection::default()))
    }

    pub fn save_profile(&self, profile: ProfileDto) -> Result<ProfilesSnapshotDto, String> {
        let snapshot = {
            let mut col = self
                .collection
                .lock()
                .map_err(|_| "profile lock poisoned".to_owned())?;
            col.upsert_profile(profile.to_domain())
                .map_err(|err| err.to_string())?;
            col.clone()
        };
        self.persist(&snapshot)?;
        self.apply_active_profile();
        (self.on_status)();
        Ok(ProfilesSnapshotDto::from(&snapshot))
    }

    pub fn delete_profile(&self, name: String) -> Result<ProfilesSnapshotDto, String> {
        let snapshot = {
            let mut col = self
                .collection
                .lock()
                .map_err(|_| "profile lock poisoned".to_owned())?;
            col.delete_profile(&name).map_err(|err| err.to_string())?;
            col.clone()
        };
        self.persist(&snapshot)?;
        self.apply_active_profile();
        (self.on_status)();
        Ok(ProfilesSnapshotDto::from(&snapshot))
    }

    pub fn set_profile_mode(
        &self,
        mode: ProfileModeDto,
        selected: Option<String>,
    ) -> Result<ProfilesSnapshotDto, String> {
        let snapshot = {
            let mut col = self
                .collection
                .lock()
                .map_err(|_| "profile lock poisoned".to_owned())?;
            col.set_mode(ProfileMode::from(mode), selected.as_deref())
                .map_err(|err| err.to_string())?;
            col.clone()
        };
        self.persist(&snapshot)?;
        self.apply_active_profile();
        (self.on_status)();
        Ok(ProfilesSnapshotDto::from(&snapshot))
    }

    pub fn shutdown(&self) {
        if let Ok(mut slot) = self.watcher.lock() {
            if let Some(mut watcher) = slot.take() {
                watcher.stop();
            }
        }
        self.runtime.shutdown();
    }

    fn persist(&self, collection: &ProfileCollection) -> Result<(), String> {
        self.store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?
            .save(collection)
            .map_err(|err| err.to_string())?;
        if let Ok(mut warning) = self.startup_warning.lock() {
            *warning = None;
        }
        Ok(())
    }

    fn lock_switcher(&self) -> Result<MutexGuard<'_, ProfileSwitcher>, String> {
        self.switcher
            .lock()
            .map_err(|_| "profile switcher lock poisoned".to_owned())
    }

    fn after_live_change(&self, clamped: DspParams, change: ConfigChange) {
        if change.hardware_config_changed {
            self.runtime
                .sync_hardware_config(clamped.enabled, clamped.intensity);
        }
        (self.on_status)();
    }

    fn effective_warning(&self, runtime_warning: Option<String>) -> Option<String> {
        runtime_warning.or_else(|| {
            self.startup_warning
                .lock()
                .ok()
                .and_then(|warning| warning.clone())
        })
    }

    fn resolve_current_profile(&self) -> HapticProfile {
        let foreground = self
            .foreground_app
            .lock()
            .ok()
            .and_then(|slot| slot.clone());
        self.collection
            .lock()
            .map(|col| col.resolve_active(foreground.as_deref()).clone())
            .unwrap_or_default()
    }

    fn apply_active_profile(&self) {
        let resolved = self.resolve_current_profile();
        let clamped = resolved.dsp.clamped();
        let change = {
            let Ok(mut switcher) = self.switcher.lock() else {
                return;
            };
            let change = self.config.update(clamped);
            switcher.sync_external(resolved.name.clone(), clamped);
            change
        };
        if let Ok(mut slot) = self.active_profile.lock() {
            *slot = resolved.name;
        }
        if change.hardware_config_changed {
            self.runtime
                .sync_hardware_config(clamped.enabled, clamped.intensity);
        }
    }
}

impl Drop for DesktopController {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn start_watcher<D>(
    prepared: &PreparedState,
    detector: D,
    poll_interval: Duration,
    sender: mpsc::Sender<WorkerCommand>,
    on_status: &StatusCallback,
) -> Result<ActiveAppWatcher, HapticError>
where
    D: ActiveAppDetector + Send + 'static,
{
    let active_clone = Arc::clone(&prepared.active_profile);
    let on_status_clone = Arc::clone(on_status);
    ActiveAppWatcher::start_shared(
        Arc::clone(&prepared.collection),
        Arc::clone(&prepared.config),
        Arc::clone(&prepared.switcher),
        detector,
        poll_interval,
        move |ev| {
            if let Ok(mut slot) = active_clone.lock() {
                *slot = ev.profile_name;
            }
            if ev.hardware_config_changed {
                let _ = sender.send(WorkerCommand::SyncHardwareConfig {
                    enabled: ev.params.enabled,
                    intensity: ev.params.intensity,
                });
            }
            on_status_clone();
        },
    )
}

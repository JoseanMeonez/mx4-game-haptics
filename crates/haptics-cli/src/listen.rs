use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use haptics_core::config::{AtomicConfig, CharacterParams, DspParams, ProfileMode};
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
    pub character: CharacterParams,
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
            character: CharacterParams::default(),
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
    let mut worker = HapticsWorker::new(
        consumer,
        sink,
        Arc::clone(&config),
        MonotonicClock::new(),
        48_000.0,
        8,
    );
    let deadline = opts
        .duration_secs
        .map(|s| Instant::now() + Duration::from_secs(s));
    let mut backoff = BackoffSchedule::new();
    while deadline.is_none_or(|d| Instant::now() < d) {
        drain_profile_switches(&switch_rx, &config, &mut worker);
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
) -> Result<
    (
        DspParams,
        AudioTarget,
        Option<haptics_core::config::ProfileCollection>,
    ),
    HapticError,
> {
    if !opts.auto_profile {
        return Ok((listen_params(opts), listen_target(opts), None));
    }
    let store = match &opts.profiles_file {
        Some(path) => TomlProfileStore::new(path),
        None => TomlProfileStore::with_default_path()?,
    };
    let collection = store.load()?;
    let fg = if collection.active_mode == ProfileMode::Auto {
        PlatformActiveAppDetector::default().foreground_executable()
    } else {
        None
    };
    let active = collection.resolve_active(fg.as_deref());
    let target = opts
        .process
        .as_ref()
        .map(|exe| AudioTarget::Process {
            executable: exe.clone(),
        })
        .unwrap_or_else(|| collection.audio_target.clone());
    Ok((active.dsp.clamped(), target, Some(collection)))
}

fn start_optional_watcher(
    collection: Option<haptics_core::config::ProfileCollection>,
    config: Arc<AtomicConfig>,
) -> Result<
    (
        Option<ActiveAppWatcher>,
        Option<mpsc::Receiver<ProfileSwitchEvent>>,
    ),
    HapticError,
> {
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
    config: &AtomicConfig,
    worker: &mut LiveWorker,
) {
    let Some(rx) = switch_rx else {
        return;
    };
    let mut hardware_changed = false;
    while let Ok(ev) = rx.try_recv() {
        println!(
            "Profile: {} (hw_changed={})",
            ev.profile_name, ev.hardware_config_changed
        );
        hardware_changed |= ev.hardware_config_changed;
    }
    if hardware_changed {
        let snap = config.snapshot();
        let _ = worker
            .sink_mut()
            .set_device_config(snap.enabled, snap.intensity);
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
    if sink
        .set_device_config(snap.enabled, snap.intensity)
        .is_err()
    {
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
        character: opts.character,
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

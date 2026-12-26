use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use haptics_core::config::AtomicConfig;
use haptics_core::engine::{audio_ring, AudioProducer, HapticsWorker};
use haptics_core::ports::{
    AudioSource, AudioTarget, ConnectionState, HapticError, HapticSink, TransportKind,
};
use haptics_hal::clock::MonotonicClock;
use haptics_hal::hid::BackoffSchedule;

pub type StatusCallback = Arc<dyn Fn() + Send + Sync>;

const AUDIO_SAMPLE_RATE: f32 = 48_000.0;
const AUDIO_RING_CAPACITY: usize = 48_000;
const RX_DRAIN_CADENCE: u64 = 8;
const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);
const WORKER_IDLE_PARK: Duration = Duration::from_millis(20);
const MAX_BLOCKS_PER_STEP: usize = 32;

type ProcessLister = Box<dyn Fn() -> (bool, Vec<String>) + Send>;
type BoxedWorker = HapticsWorker<BoxedSink, MonotonicClock>;

/// Connected MX4 sink plus metadata surfaced by `get_status`.
pub struct ConnectedBackend {
    pub sink: Box<dyn HapticSink + Send>,
    pub transport: TransportKind,
    pub waveforms: Vec<u8>,
    pub warning: Option<String>,
}

/// Abstracts live OS/HID adapters so `DesktopController` is testable without hardware.
pub trait EngineBackend: Send + 'static {
    fn connect(&mut self) -> Result<ConnectedBackend, HapticError>;
    fn create_audio_source(&mut self, producer: AudioProducer) -> Box<dyn AudioSource + Send>;
    fn list_audio_processes(&self) -> (bool, Vec<String>);
    fn permission_warning(&self) -> Option<String>;
}

#[derive(Debug, Clone)]
pub struct RuntimeState {
    pub connection: ConnectionState,
    pub waveforms: Vec<u8>,
    pub warning: Option<String>,
}

impl Default for RuntimeState {
    fn default() -> Self {
        Self {
            connection: ConnectionState::Disconnected,
            waveforms: Vec::new(),
            warning: None,
        }
    }
}

pub enum WorkerCommand {
    TestWaveform {
        waveform_id: u8,
        reply: mpsc::Sender<Result<(), String>>,
    },
    SyncHardwareConfig {
        enabled: bool,
        intensity: u8,
    },
    SwitchAudioTarget {
        target: AudioTarget,
        reply: mpsc::Sender<Result<(), String>>,
    },
    Shutdown,
}

struct BoxedSink(Box<dyn HapticSink + Send>);

impl HapticSink for BoxedSink {
    fn play_waveform(&mut self, waveform_id: u8) -> Result<(), HapticError> {
        self.0.play_waveform(waveform_id)
    }

    fn drain_rx(&mut self) {
        self.0.drain_rx();
    }

    fn set_device_config(&mut self, enabled: bool, intensity: u8) -> Result<(), HapticError> {
        self.0.set_device_config(enabled, intensity)
    }

    fn connection_state(&self) -> ConnectionState {
        self.0.connection_state()
    }
}

struct DisconnectedSink;

impl HapticSink for DisconnectedSink {
    fn play_waveform(&mut self, _waveform_id: u8) -> Result<(), HapticError> {
        Err(HapticError::Disconnected)
    }

    fn drain_rx(&mut self) {}

    fn set_device_config(&mut self, _enabled: bool, _intensity: u8) -> Result<(), HapticError> {
        Err(HapticError::Disconnected)
    }

    fn connection_state(&self) -> ConnectionState {
        ConnectionState::Disconnected
    }
}

/// Single-owner background engine owning both the HID sink and OS audio capture source.
pub struct EngineRuntime {
    tx: mpsc::Sender<WorkerCommand>,
    worker_thread: thread::Thread,
    state: Arc<Mutex<RuntimeState>>,
    process_selection_supported: bool,
    cached_processes: Arc<Mutex<Vec<String>>>,
    backend_lister: Arc<Mutex<Option<ProcessLister>>>,
    handle: Mutex<Option<JoinHandle<()>>>,
}

impl EngineRuntime {
    pub fn start(
        mut backend: Box<dyn EngineBackend>,
        config: Arc<AtomicConfig>,
        initial_target: AudioTarget,
        on_status: StatusCallback,
    ) -> Result<Self, HapticError> {
        let (process_selection_supported, processes) = backend.list_audio_processes();
        let state = Arc::new(Mutex::new(RuntimeState::default()));
        let state_thread = Arc::clone(&state);
        let (tx, rx) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("mx4-desktop-worker".to_owned())
            .spawn(move || {
                let ctx = WorkerContext {
                    backend: backend.as_mut(),
                    config,
                    rx,
                    state: state_thread,
                    on_status,
                };
                run_worker(ctx, initial_target);
            })
            .map_err(|err| HapticError::DeviceIo(err.to_string()))?;
        let worker_thread = handle.thread().clone();
        Ok(Self {
            tx,
            worker_thread,
            state,
            process_selection_supported,
            cached_processes: Arc::new(Mutex::new(processes)),
            backend_lister: Arc::new(Mutex::new(None)),
            handle: Mutex::new(Some(handle)),
        })
    }

    #[must_use]
    pub fn command_sender(&self) -> mpsc::Sender<WorkerCommand> {
        self.tx.clone()
    }

    pub fn set_process_lister(&self, lister: Box<dyn Fn() -> (bool, Vec<String>) + Send>) {
        if let Ok(mut slot) = self.backend_lister.lock() {
            *slot = Some(lister);
        }
    }

    #[must_use]
    pub fn process_list(&self) -> (bool, Vec<String>) {
        if let Ok(slot) = self.backend_lister.lock() {
            if let Some(lister) = slot.as_ref() {
                let (supported, list) = lister();
                if let Ok(mut cache) = self.cached_processes.lock() {
                    *cache = list.clone();
                }
                return (supported, list);
            }
        }
        let list = self
            .cached_processes
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        (self.process_selection_supported, list)
    }

    #[must_use]
    pub fn snapshot(&self) -> RuntimeState {
        self.state
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn test_waveform(&self, waveform_id: u8) -> Result<(), String> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(WorkerCommand::TestWaveform { waveform_id, reply })
            .map_err(|_| "engine worker stopped".to_owned())?;
        self.worker_thread.unpark();
        wait_reply(response, "timed out waiting for haptic pulse")
    }

    pub fn sync_hardware_config(&self, enabled: bool, intensity: u8) {
        if self
            .tx
            .send(WorkerCommand::SyncHardwareConfig { enabled, intensity })
            .is_ok()
        {
            self.worker_thread.unpark();
        }
    }

    pub fn switch_audio_target(&self, target: AudioTarget) -> Result<(), String> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(WorkerCommand::SwitchAudioTarget { target, reply })
            .map_err(|_| "engine worker stopped".to_owned())?;
        self.worker_thread.unpark();
        wait_reply(response, "timed out switching audio target")
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(WorkerCommand::Shutdown);
        self.worker_thread.unpark();
        if let Ok(mut slot) = self.handle.lock() {
            if let Some(handle) = slot.take() {
                let _ = handle.join();
            }
        }
    }
}

fn wait_reply(
    response: mpsc::Receiver<Result<(), String>>,
    timeout_message: &str,
) -> Result<(), String> {
    response
        .recv_timeout(COMMAND_TIMEOUT)
        .map_err(|_| timeout_message.to_owned())?
}

struct WorkerContext<'a> {
    backend: &'a mut dyn EngineBackend,
    config: Arc<AtomicConfig>,
    rx: mpsc::Receiver<WorkerCommand>,
    state: Arc<Mutex<RuntimeState>>,
    on_status: StatusCallback,
}

struct WorkerLoop {
    backoff: BackoffSchedule,
    next_retry: Instant,
    hid_warning: Option<String>,
    audio_warning: Option<String>,
    permission_warning: Option<String>,
}

impl WorkerLoop {
    fn new() -> Self {
        Self {
            backoff: BackoffSchedule::new(),
            next_retry: Instant::now(),
            hid_warning: None,
            audio_warning: None,
            permission_warning: None,
        }
    }

    fn effective_warning(&self) -> Option<String> {
        self.hid_warning
            .clone()
            .or_else(|| self.audio_warning.clone())
            .or_else(|| self.permission_warning.clone())
    }
}

fn run_worker(mut ctx: WorkerContext<'_>, initial_target: AudioTarget) {
    let (producer, consumer) = audio_ring(AUDIO_RING_CAPACITY);
    consumer.register_current_thread();
    let mut audio = ctx.backend.create_audio_source(producer);
    let mut loop_state = WorkerLoop::new();
    start_audio(&ctx, audio.as_mut(), &initial_target, &mut loop_state);
    let mut worker = HapticsWorker::new(
        consumer,
        BoxedSink(Box::new(DisconnectedSink)),
        Arc::clone(&ctx.config),
        MonotonicClock::new(),
        AUDIO_SAMPLE_RATE,
        RX_DRAIN_CADENCE,
    );
    while step_worker(&mut ctx, &mut worker, audio.as_mut(), &mut loop_state) {}
    audio.stop();
}

fn start_audio(
    ctx: &WorkerContext<'_>,
    audio: &mut dyn AudioSource,
    target: &AudioTarget,
    loop_state: &mut WorkerLoop,
) {
    loop_state.audio_warning = match audio.start(target) {
        Ok(()) => None,
        Err(err) => Some(err.to_string()),
    };
    publish_warning(&ctx.state, loop_state, &ctx.on_status);
}

fn step_worker(
    ctx: &mut WorkerContext<'_>,
    worker: &mut BoxedWorker,
    audio: &mut dyn AudioSource,
    loop_state: &mut WorkerLoop,
) -> bool {
    if !handle_commands(
        &ctx.rx,
        worker,
        audio,
        &ctx.state,
        loop_state,
        &ctx.on_status,
    ) {
        return false;
    }
    try_reconnect(ctx, worker, loop_state);
    sync_permission_warning(ctx, loop_state);
    let mut drained = 0usize;
    while drained < MAX_BLOCKS_PER_STEP && worker.has_full_block() {
        let _ = worker.poll_once();
        drained += 1;
        if worker.sink().connection_state() == ConnectionState::Disconnected {
            break;
        }
    }
    if worker.sink().connection_state() == ConnectionState::Disconnected {
        mark_disconnected(&ctx.state, &ctx.on_status);
    }
    if !worker.has_full_block() {
        thread::park_timeout(WORKER_IDLE_PARK);
    }
    true
}

fn handle_commands(
    rx: &mpsc::Receiver<WorkerCommand>,
    worker: &mut BoxedWorker,
    audio: &mut dyn AudioSource,
    state: &Arc<Mutex<RuntimeState>>,
    loop_state: &mut WorkerLoop,
    on_status: &StatusCallback,
) -> bool {
    while let Ok(cmd) = rx.try_recv() {
        if !execute_command(cmd, worker, audio, state, loop_state, on_status) {
            return false;
        }
    }
    true
}

fn execute_command(
    cmd: WorkerCommand,
    worker: &mut BoxedWorker,
    audio: &mut dyn AudioSource,
    state: &Arc<Mutex<RuntimeState>>,
    loop_state: &mut WorkerLoop,
    on_status: &StatusCallback,
) -> bool {
    match cmd {
        WorkerCommand::TestWaveform { waveform_id, reply } => {
            handle_test_waveform(waveform_id, &reply, worker, state, on_status);
        }
        WorkerCommand::SyncHardwareConfig { enabled, intensity } => {
            handle_sync_config(enabled, intensity, worker, state, on_status);
        }
        WorkerCommand::SwitchAudioTarget { target, reply } => {
            let res = switch_audio_target(audio, &target, state, loop_state, on_status);
            let _ = reply.send(res);
        }
        WorkerCommand::Shutdown => return false,
    }
    true
}

fn handle_test_waveform(
    waveform_id: u8,
    reply: &mpsc::Sender<Result<(), String>>,
    worker: &mut BoxedWorker,
    state: &Arc<Mutex<RuntimeState>>,
    on_status: &StatusCallback,
) {
    let res = worker
        .sink_mut()
        .play_waveform(waveform_id)
        .map_err(|err| err.to_string());
    if res.is_err() {
        mark_disconnected(state, on_status);
    }
    let _ = reply.send(res);
}

fn handle_sync_config(
    enabled: bool,
    intensity: u8,
    worker: &mut BoxedWorker,
    state: &Arc<Mutex<RuntimeState>>,
    on_status: &StatusCallback,
) {
    if worker
        .sink_mut()
        .set_device_config(enabled, intensity)
        .is_err()
    {
        mark_disconnected(state, on_status);
    }
}

fn switch_audio_target(
    audio: &mut dyn AudioSource,
    target: &AudioTarget,
    state: &Arc<Mutex<RuntimeState>>,
    loop_state: &mut WorkerLoop,
    on_status: &StatusCallback,
) -> Result<(), String> {
    let res = audio.start(target).map_err(|err| err.to_string());
    loop_state.audio_warning = res.as_ref().err().cloned();
    publish_warning(state, loop_state, on_status);
    res
}

fn try_reconnect(
    ctx: &mut WorkerContext<'_>,
    worker: &mut BoxedWorker,
    loop_state: &mut WorkerLoop,
) {
    if worker.sink().connection_state() != ConnectionState::Disconnected {
        return;
    }
    if Instant::now() < loop_state.next_retry {
        return;
    }
    match ctx.backend.connect() {
        Ok(conn) => apply_connection(ctx, worker, conn, loop_state),
        Err(err) => schedule_retry(ctx, loop_state, err),
    }
}

fn apply_connection(
    ctx: &WorkerContext<'_>,
    worker: &mut BoxedWorker,
    mut conn: ConnectedBackend,
    loop_state: &mut WorkerLoop,
) {
    let snap = ctx.config.snapshot();
    let _ = conn.sink.set_device_config(snap.enabled, snap.intensity);
    let _ = worker.replace_sink(BoxedSink(conn.sink));
    loop_state.backoff.reset();
    loop_state.hid_warning = conn.warning.clone();
    if let Ok(mut guard) = ctx.state.lock() {
        guard.connection = ConnectionState::Connected(conn.transport);
        guard.waveforms = conn.waveforms;
    }
    publish_warning(&ctx.state, loop_state, &ctx.on_status);
    (ctx.on_status)();
}

fn schedule_retry(ctx: &WorkerContext<'_>, loop_state: &mut WorkerLoop, err: HapticError) {
    let delay = Duration::from_millis(loop_state.backoff.next_delay_ms());
    loop_state.next_retry = Instant::now() + delay;
    if let HapticError::PermissionDenied(msg) = err {
        loop_state.hid_warning = Some(msg);
        publish_warning(&ctx.state, loop_state, &ctx.on_status);
    }
}

fn sync_permission_warning(ctx: &WorkerContext<'_>, loop_state: &mut WorkerLoop) {
    let warning = ctx.backend.permission_warning();
    if warning != loop_state.permission_warning {
        loop_state.permission_warning = warning;
        publish_warning(&ctx.state, loop_state, &ctx.on_status);
    }
}

fn publish_warning(
    state: &Arc<Mutex<RuntimeState>>,
    loop_state: &WorkerLoop,
    on_status: &StatusCallback,
) {
    update_warning(state, loop_state.effective_warning(), on_status);
}

fn mark_disconnected(state: &Arc<Mutex<RuntimeState>>, on_status: &StatusCallback) {
    let mut changed = false;
    if let Ok(mut guard) = state.lock() {
        if guard.connection != ConnectionState::Disconnected {
            guard.connection = ConnectionState::Disconnected;
            changed = true;
        }
    }
    if changed {
        on_status();
    }
}

fn update_warning(
    state: &Arc<Mutex<RuntimeState>>,
    warning: Option<String>,
    on_status: &StatusCallback,
) {
    let mut changed = false;
    if let Ok(mut guard) = state.lock() {
        if guard.warning != warning {
            guard.warning = warning;
            changed = true;
        }
    }
    if changed {
        on_status();
    }
}

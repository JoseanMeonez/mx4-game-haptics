use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
#[cfg(windows)]
use std::time::Duration;
use std::time::Instant;

use haptics_core::config::{AtomicConfig, DspParams};
use haptics_core::engine::{audio_ring, HapticsWorker, BLOCK_SIZE};
#[cfg(windows)]
use haptics_core::ports::{AudioSource, AudioTarget, ConnectionState};
use haptics_core::ports::{Clock, HapticError, HapticSink, TransportKind};
#[cfg(windows)]
use haptics_hal::audio::WasapiLoopbackSource;
#[cfg(windows)]
use haptics_hal::clock::MonotonicClock;
use haptics_hal::hid::open_mx4_sink;
#[cfg(windows)]
use haptics_hal::hid::{BackoffSchedule, HidapiTransport, HidppMx4Sink};
use haptics_hal::mock::{MockHapticSink, SyntheticAudioSource};

const BENCH_STEP_MS: u64 = 5;

struct StepClock(AtomicU64);

impl Clock for StepClock {
    fn now_ms(&self) -> u64 {
        self.0.fetch_add(BENCH_STEP_MS, Ordering::Relaxed)
    }
}

#[derive(Debug, Clone)]
pub struct ListenOptions {
    pub process: Option<String>,
    pub lowpass_hz: f32,
    pub threshold: f32,
    pub cooldown_ms: u32,
    pub intensity: u8,
    pub duration_secs: Option<u64>,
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
        }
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

#[cfg(windows)]
pub fn run_listen(opts: ListenOptions) -> Result<(), HapticError> {
    let (mut sink, session) = open_mx4_sink()?;
    sink.set_device_config(true, opts.intensity)?;
    let config = Arc::new(AtomicConfig::new(listen_params(&opts)));
    let (producer, consumer) = audio_ring(48_000);
    let mut source = WasapiLoopbackSource::new(producer);
    let target = listen_target(&opts);
    source.start(&target)?;
    println!(
        "Listening on {:?} -> MX Master 4 {:?} (slot 0x{:02x}). Press Ctrl+C to stop.",
        target, session.transport_kind, session.feature_index
    );

    let mut worker = HapticsWorker::new(consumer, sink, config, MonotonicClock::new(), 48_000.0, 8);
    let deadline = opts
        .duration_secs
        .map(|s| Instant::now() + Duration::from_secs(s));
    let mut backoff = BackoffSchedule::new();
    while deadline.is_none_or(|d| Instant::now() < d) {
        if worker.sink().connection_state() == ConnectionState::Disconnected {
            if !reconnect_sink(&mut worker, &mut backoff, opts.intensity, deadline) {
                break;
            }
        } else {
            report_next_pulse(&mut worker);
        }
    }
    source.stop();
    Ok(())
}

#[cfg(windows)]
type LiveWorker = HapticsWorker<HidppMx4Sink<HidapiTransport>, MonotonicClock>;

#[cfg(windows)]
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

#[cfg(windows)]
fn reconnect_sink(
    worker: &mut LiveWorker,
    backoff: &mut BackoffSchedule,
    intensity: u8,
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
    if sink.set_device_config(true, intensity).is_err() {
        return true;
    }
    let _ = worker.replace_sink(sink);
    backoff.reset();
    true
}

#[cfg(windows)]
fn listen_params(opts: &ListenOptions) -> DspParams {
    DspParams {
        lowpass_hz: opts.lowpass_hz,
        threshold: opts.threshold,
        cooldown_ms: opts.cooldown_ms,
        intensity: opts.intensity,
        ..DspParams::default()
    }
}

#[cfg(windows)]
fn listen_target(opts: &ListenOptions) -> AudioTarget {
    match &opts.process {
        Some(executable) => AudioTarget::Process {
            executable: executable.clone(),
        },
        None => AudioTarget::SystemOutput,
    }
}

#[cfg(not(windows))]
pub fn run_listen(_opts: ListenOptions) -> Result<(), HapticError> {
    Err(HapticError::AudioUnavailable(
        "live audio capture is implemented for Windows WASAPI in Phase 2".to_owned(),
    ))
}

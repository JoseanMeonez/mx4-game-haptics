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

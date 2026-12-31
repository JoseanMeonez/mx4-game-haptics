use core::f32::consts::TAU;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use haptics_core::config::{AtomicConfig, DspParams};
use haptics_core::engine::{audio_ring, HapticsWorker, BLOCK_SIZE};
use haptics_core::ports::{Clock, ConnectionState, HapticError, HapticSink, TransportKind};

struct SpySink {
    played: Vec<u8>,
    drain_calls: usize,
}

impl SpySink {
    fn new() -> Self {
        Self {
            played: Vec::new(),
            drain_calls: 0,
        }
    }
}

impl HapticSink for SpySink {
    fn play_waveform(&mut self, waveform_id: u8) -> Result<(), HapticError> {
        self.played.push(waveform_id);
        Ok(())
    }

    fn drain_rx(&mut self) {
        self.drain_calls += 1;
    }

    fn set_device_config(&mut self, _enabled: bool, _intensity: u8) -> Result<(), HapticError> {
        Ok(())
    }

    fn connection_state(&self) -> ConnectionState {
        ConnectionState::Connected(TransportKind::LogiBolt)
    }
}

struct FakeClock(AtomicU64);

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

#[test]
fn producer_mixes_stereo_and_drops_without_blocking_on_overflow() {
    let (mut producer, mut consumer) = audio_ring(4);
    let interleaved = [1.0f32, 0.0, 0.5, 0.5, 0.0, 1.0, -1.0, 1.0, 0.8, 0.8];
    let dropped = producer.push_interleaved(&interleaved, 2);
    assert_eq!(dropped, 1);

    let mut out = [0.0f32; 4];
    assert_eq!(consumer.pop_block(&mut out), 4);
    assert_eq!(out, [0.5, 0.5, 0.5, 0.0]);
}

#[test]
fn worker_dispatches_pulse_and_drains_rx_on_cadence() {
    let (mut producer, consumer) = audio_ring(BLOCK_SIZE * 8);
    let config = Arc::new(AtomicConfig::new(DspParams::default()));
    let clock = FakeClock(AtomicU64::new(0));
    let mut worker = HapticsWorker::new(consumer, SpySink::new(), config, clock, 48_000.0, 2);

    let mut mono = [0.0f32; BLOCK_SIZE * 4];
    for (i, slot) in mono.iter_mut().enumerate().take(720) {
        *slot = (TAU * 80.0 * i as f32 / 48_000.0).sin();
    }
    assert_eq!(producer.push_mono(&mono), 0);

    for step in 0..4u64 {
        worker.clock().0.store(step * 5, Ordering::Relaxed);
        let _ = worker.poll_once();
    }
    assert_eq!(worker.sink().played, vec![2]);
    assert_eq!(worker.sink().drain_calls, 2);
}

#[test]
fn worker_skips_dispatch_when_disabled_and_stays_under_latency_budget() {
    let (mut producer, consumer) = audio_ring(BLOCK_SIZE * 100);
    let params = DspParams {
        enabled: false,
        ..DspParams::default()
    };
    let config = Arc::new(AtomicConfig::new(params));
    let clock = FakeClock(AtomicU64::new(0));
    let mut worker = HapticsWorker::new(consumer, SpySink::new(), config, clock, 48_000.0, 8);

    let block = [0.5f32; BLOCK_SIZE];
    for _ in 0..100 {
        assert_eq!(producer.push_mono(&block), 0);
    }

    let start = Instant::now();
    for _ in 0..100 {
        assert!(worker.poll_once().is_none());
    }
    let elapsed = start.elapsed();
    assert!(worker.sink().played.is_empty());
    assert!(elapsed.as_millis() < 100, "100 blocks took {elapsed:?}");
}

fn varied_params(i: u32) -> DspParams {
    DspParams {
        lowpass_hz: 80.0 + (i % 5) as f32 * 10.0,
        threshold: 0.15 + (i % 3) as f32 * 0.05,
        cooldown_ms: 16 + (i % 4) * 4,
        ..DspParams::default()
    }
}

#[test]
fn zero_capacity_ring_and_zero_channels_do_not_panic() {
    let (mut producer, _consumer) = audio_ring(0);
    assert_eq!(producer.push_interleaved(&[1.0, 2.0], 0), 0);
}

#[test]
fn has_full_block_reflects_ring_availability_across_burst_drain() {
    let (mut producer, consumer) = audio_ring(BLOCK_SIZE * 16);
    let config = Arc::new(AtomicConfig::new(DspParams::default()));
    let clock = FakeClock(AtomicU64::new(0));
    let mut worker = HapticsWorker::new(consumer, SpySink::new(), config, clock, 48_000.0, 8);

    let silence = [0.0f32; BLOCK_SIZE];
    for _ in 0..10 {
        assert_eq!(producer.push_mono(&silence), 0);
    }
    let burst: Vec<f32> = (0..BLOCK_SIZE * 2)
        .map(|i| (TAU * 80.0 * i as f32 / 48_000.0).sin())
        .collect();
    assert_eq!(producer.push_mono(&burst), 0);

    for step in 0..12u64 {
        assert!(worker.has_full_block(), "missing block at step {step}");
        worker.clock().0.store(step * 5, Ordering::Relaxed);
        let _ = worker.poll_once();
    }
    assert!(!worker.has_full_block());
    assert_eq!(worker.sink().played, vec![2]);
}

#[test]
fn concurrent_producer_config_and_worker_run_without_deadlock() {
    let (mut producer, consumer) = audio_ring(BLOCK_SIZE * 32);
    let config = Arc::new(AtomicConfig::new(DspParams::default()));
    let clock = FakeClock(AtomicU64::new(0));
    let mut worker =
        HapticsWorker::new(consumer, SpySink::new(), config.clone(), clock, 48_000.0, 4);
    let block = [0.25f32; BLOCK_SIZE];

    std::thread::scope(|scope| {
        let producer_thread = scope.spawn(move || {
            for _ in 0..32 {
                let _ = producer.push_mono(&block);
            }
        });
        let config_thread = scope.spawn(move || {
            for i in 0..128u32 {
                let _ = config.update(varied_params(i));
            }
        });
        scope.spawn(move || {
            for i in 0..32u64 {
                worker.clock().0.store(i * 5, Ordering::Relaxed);
                let _ = worker.poll_once();
            }
        });
        producer_thread.join().expect("producer thread");
        config_thread.join().expect("config thread");
    });
}

#[test]
fn producer_unparks_registered_consumer_thread_when_block_ready() {
    let (mut producer, consumer) = audio_ring(BLOCK_SIZE * 4);
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        consumer.register_current_thread();
        let _ = ready_tx.send(());
        let start = Instant::now();
        while consumer.available() < BLOCK_SIZE && start.elapsed().as_secs() < 2 {
            std::thread::park_timeout(std::time::Duration::from_secs(2));
        }
        (consumer.available(), start.elapsed())
    });
    ready_rx.recv().expect("consumer registered");
    std::thread::sleep(std::time::Duration::from_millis(10));
    let wake_start = Instant::now();
    assert_eq!(producer.push_mono(&[0.5f32; BLOCK_SIZE]), 0);
    let (available, _total) = handle.join().expect("consumer join");
    assert_eq!(available, BLOCK_SIZE);
    assert!(
        wake_start.elapsed().as_millis() < 250,
        "waker took {:?}",
        wake_start.elapsed()
    );
}

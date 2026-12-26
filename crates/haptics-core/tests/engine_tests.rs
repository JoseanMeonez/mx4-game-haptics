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
    assert_eq!(worker.sink().played, vec![1]);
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

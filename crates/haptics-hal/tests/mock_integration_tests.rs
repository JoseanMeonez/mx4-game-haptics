use std::sync::Arc;
use std::time::Instant;

use haptics_core::config::{AtomicConfig, DspParams};
use haptics_core::engine::{audio_ring, HapticsWorker, BLOCK_SIZE};
use haptics_core::ports::{Clock, ConnectionState, HapticError, HapticSink, TransportKind};
use haptics_hal::clock::MonotonicClock;
use haptics_hal::mock::{MockHapticSink, SyntheticAudioSource};

#[derive(Default)]
struct ManualClock(u64);

impl Clock for ManualClock {
    fn now_ms(&self) -> u64 {
        self.0
    }
}

#[test]
fn synthetic_pipeline_emits_expected_pulses_and_stays_fast() {
    let (mut producer, consumer) = audio_ring(BLOCK_SIZE * 100);
    let config = Arc::new(AtomicConfig::new(DspParams::default()));
    let mut worker = HapticsWorker::new(
        consumer,
        MockHapticSink::connected(TransportKind::LogiBolt),
        config,
        ManualClock::default(),
        48_000.0,
        4,
    );

    let source = SyntheticAudioSource::new(48_000.0);
    let mut block = [0.0f32; BLOCK_SIZE];
    source.fill_burst(&mut block, 80.0, 1.0, 0);
    assert_eq!(producer.push_mono(&block), 0);

    for _ in 1..100 {
        source.fill_silence(&mut block);
        assert_eq!(producer.push_mono(&block), 0);
    }

    let start = Instant::now();
    let mut emitted = 0usize;
    for _ in 0..100 {
        if worker.poll_once().is_some() {
            emitted += 1;
        }
    }
    let avg_us = start.elapsed().as_micros() / 100;
    assert_eq!(emitted, 1);
    assert_eq!(worker.sink().played(), &[1]);
    assert_eq!(worker.sink().drain_count(), 25);
    assert!(
        avg_us < 1_000,
        "average block time {avg_us} us exceeded 1000 us"
    );
}

#[test]
fn mock_sink_tracks_config_and_disconnect_errors() {
    let mut sink = MockHapticSink::connected(TransportKind::BluetoothLe);
    assert_eq!(
        sink.connection_state(),
        ConnectionState::Connected(TransportKind::BluetoothLe)
    );
    assert!(sink.set_device_config(true, 85).is_ok());
    assert_eq!(sink.last_config(), Some((true, 85)));

    sink.set_connected(false);
    assert_eq!(sink.connection_state(), ConnectionState::Disconnected);
    assert_eq!(sink.play_waveform(4), Err(HapticError::Disconnected));
    assert_eq!(
        sink.set_device_config(false, 0),
        Err(HapticError::Disconnected)
    );

    let clock = MonotonicClock::new();
    let first = clock.now_ms();
    let second = clock.now_ms();
    assert!(second >= first);
}

# Phase 2 — haptics-hal Mocks, Windows Raw HID & WASAPI Loopback, and haptics-cli Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use Orca `/orchestration` (`--agent opencode --model opencode-go/deepseek-v4.1-flash --effort max`) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build `crates/haptics-hal` (deterministic mocks, HID++ `0x19b0` handshake/backoff, `HidppMx4Sink` over `hidapi 2.6`, zero-allocation PCM decoding, and Windows WASAPI system/process loopback) plus `crates/haptics-cli` (`probe`, `play`, `bench`, `listen`) for real Logitech MX Master 4 verification without touching `haptics-core` contracts.

**Architecture:** `haptics-hal` implements the hexagonal ports defined in `haptics-core::ports` behind testable abstractions (`HidTransport`, pure `pcm` decoders, `MockHapticSink`, `SyntheticAudioSource`). Dependencies are introduced strictly in the task that first uses them so Cargo 1.101 `cargo::unused_dependencies` stays at zero warnings on every commit. `hidapi 2.6` uses `windows-native` on Windows so compilation works cleanly with the installed `x86_64-pc-windows-gnu` toolchain.

**Tech Stack:** Rust 2021 (`stable-x86_64-pc-windows-gnu`), `haptics-core`, `hidapi = "2.6"` (`windows-native` on Windows), `wasapi = "0.22"` (Windows), `windows-sys = "0.59"` (Windows ToolHelp PID lookup). Every production function stays `<= 40` lines and cognitive complexity `<= 10` per `clippy.toml`.

---

## File Structure Map

```text
my-game-haptics/
├── Cargo.toml                                         # Add crates/haptics-hal (T1), crates/haptics-cli (T5)
└── crates/
    ├── haptics-hal/
    │   ├── Cargo.toml                                 # T1: haptics-core; T3: hidapi; T4: wasapi + windows-sys
    │   ├── src/
    │   │   ├── lib.rs                                 # Public crate exports
    │   │   ├── clock.rs                               # MonotonicClock implementing Clock (~25 lines)
    │   │   ├── mock/
    │   │   │   ├── mod.rs                             # Re-exports MockHapticSink, SyntheticAudioSource
    │   │   │   ├── sink.rs                            # Deterministic MockHapticSink (~60 lines)
    │   │   │   └── audio.rs                           # SyntheticAudioSource (~65 lines)
    │   │   ├── hid/
    │   │   │   ├── mod.rs                             # HidTransport trait + re-exports (~50 lines)
    │   │   │   ├── handshake.rs                       # probe_mx4, RX filtering, BackoffSchedule (~115 lines)
    │   │   │   ├── sink.rs                            # HidppMx4Sink implementing HapticSink (~75 lines)
    │   │   │   └── hidapi_transport.rs                # HidapiTransport + vendor discovery (~110 lines)
    │   │   └── audio/
    │   │       ├── mod.rs                             # Re-exports PCM decoder + Windows WASAPI source
    │   │       ├── pcm.rs                             # Zero-alloc f32/i16 LE PCM decoders (~45 lines)
    │   │       ├── process_lookup.rs                  # #[cfg(windows)] ToolHelp PID lookup (~55 lines)
    │   │       └── wasapi_source.rs                   # #[cfg(windows)] WasapiLoopbackSource (~120 lines)
    │   └── tests/
    │       ├── mock_integration_tests.rs              # Full pipeline & latency sanity tests
    │       ├── hid_handshake_tests.rs                 # FakeTransport handshake, Bolt/BLE, backoff, discovery
    │       └── pcm_decode_tests.rs                    # Zero-alloc f32/i16 PCM decoding tests
    └── haptics-cli/
        ├── Cargo.toml                                 # Depends on haptics-core + haptics-hal
        └── src/
            ├── main.rs                                # Arg parsing & command dispatch (~85 lines)
            └── commands.rs                            # probe, play, bench, listen (~115 lines)
```

---

### Task 1: Workspace Expansion (`haptics-hal`), `MonotonicClock`, and Deterministic Mocks (TDD)

**Files:**
- Modify: `Cargo.toml`
- Create: `crates/haptics-hal/Cargo.toml`
- Create: `crates/haptics-hal/src/lib.rs`
- Create: `crates/haptics-hal/src/clock.rs`
- Create: `crates/haptics-hal/src/mock/mod.rs`
- Create: `crates/haptics-hal/src/mock/sink.rs`
- Create: `crates/haptics-hal/src/mock/audio.rs`
- Create: `crates/haptics-hal/tests/mock_integration_tests.rs`

- [ ] **Step 1: Add `"crates/haptics-hal"` to root `Cargo.toml` and create initial `crates/haptics-hal/Cargo.toml` + `src/lib.rs`**

Root `Cargo.toml` (`members` line):

```toml
members = ["crates/haptics-core", "crates/haptics-hal"]
```

`crates/haptics-hal/Cargo.toml`:

```toml
[package]
name = "haptics-hal"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
haptics-core = { path = "../haptics-core" }

[lints]
workspace = true
```

`crates/haptics-hal/src/lib.rs`:

```rust
//! Platform HAL adapters and deterministic test doubles for MX Master 4 haptics.
```

- [ ] **Step 2: Write the failing integration tests in `crates/haptics-hal/tests/mock_integration_tests.rs`**

```rust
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

    let mut source = SyntheticAudioSource::new(48_000.0);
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
    assert!(avg_us < 1_000, "average block time {avg_us} us exceeded 1000 us");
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
    assert_eq!(sink.set_device_config(false, 0), Err(HapticError::Disconnected));

    let clock = MonotonicClock::new();
    let first = clock.now_ms();
    let second = clock.now_ms();
    assert!(second >= first);
}
```

- [ ] **Step 3: Run test to verify it fails**

Run: `cargo test --package haptics-hal --test mock_integration_tests`
Expected: FAIL with unresolved imports `haptics_hal::clock` and `haptics_hal::mock`.

- [ ] **Step 4: Implement `clock.rs`, `mock/sink.rs`, `mock/audio.rs`, `mock/mod.rs`, and update `src/lib.rs`**

`crates/haptics-hal/src/clock.rs`:

```rust
use std::time::Instant;

use haptics_core::ports::Clock;

/// Monotonic millisecond clock anchored at construction time.
#[derive(Debug, Clone)]
pub struct MonotonicClock {
    origin: Instant,
}

impl Default for MonotonicClock {
    fn default() -> Self {
        Self::new()
    }
}

impl MonotonicClock {
    #[must_use]
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Clock for MonotonicClock {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}
```

`crates/haptics-hal/src/mock/sink.rs`:

```rust
use haptics_core::ports::{ConnectionState, HapticError, HapticSink, TransportKind};

/// Deterministic in-memory `HapticSink` for integration tests and benchmarks.
#[derive(Debug, Clone)]
pub struct MockHapticSink {
    state: ConnectionState,
    default_transport: TransportKind,
    played: Vec<u8>,
    drain_count: usize,
    last_config: Option<(bool, u8)>,
}

impl MockHapticSink {
    #[must_use]
    pub fn connected(transport: TransportKind) -> Self {
        Self {
            state: ConnectionState::Connected(transport),
            default_transport: transport,
            played: Vec::new(),
            drain_count: 0,
            last_config: None,
        }
    }

    pub fn set_connected(&mut self, connected: bool) {
        self.state = if connected {
            ConnectionState::Connected(self.default_transport)
        } else {
            ConnectionState::Disconnected
        };
    }

    #[must_use]
    pub fn played(&self) -> &[u8] {
        &self.played
    }

    #[must_use]
    pub fn drain_count(&self) -> usize {
        self.drain_count
    }

    #[must_use]
    pub fn last_config(&self) -> Option<(bool, u8)> {
        self.last_config
    }
}

impl HapticSink for MockHapticSink {
    fn play_waveform(&mut self, waveform_id: u8) -> Result<(), HapticError> {
        if self.state == ConnectionState::Disconnected {
            return Err(HapticError::Disconnected);
        }
        self.played.push(waveform_id);
        Ok(())
    }

    fn drain_rx(&mut self) {
        self.drain_count += 1;
    }

    fn set_device_config(&mut self, enabled: bool, intensity: u8) -> Result<(), HapticError> {
        if self.state == ConnectionState::Disconnected {
            return Err(HapticError::Disconnected);
        }
        self.last_config = Some((enabled, intensity));
        Ok(())
    }

    fn connection_state(&self) -> ConnectionState {
        self.state
    }
}
```

`crates/haptics-hal/src/mock/audio.rs`:

```rust
use core::f32::consts::TAU;

/// Deterministic mono waveform generator for hardware-free pipeline testing.
#[derive(Debug, Clone, Copy)]
pub struct SyntheticAudioSource {
    sample_rate: f32,
}

impl SyntheticAudioSource {
    #[must_use]
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate: sample_rate.max(1.0),
        }
    }

    pub fn fill_silence(&self, out: &mut [f32]) {
        out.fill(0.0);
    }

    pub fn fill_burst(&self, out: &mut [f32], freq_hz: f32, amplitude: f32, start_sample: usize) {
        for (i, slot) in out.iter_mut().enumerate() {
            let phase = TAU * freq_hz * (start_sample + i) as f32 / self.sample_rate;
            *slot = amplitude * phase.sin();
        }
    }
}
```

`crates/haptics-hal/src/mock/mod.rs`:

```rust
mod audio;
mod sink;

pub use audio::SyntheticAudioSource;
pub use sink::MockHapticSink;
```

`crates/haptics-hal/src/lib.rs`:

```rust
//! Platform HAL adapters and deterministic test doubles for MX Master 4 haptics.

pub mod clock;
pub mod mock;
```

- [ ] **Step 5: Verify formatting, Clippy, and tests**

Run:

```powershell
cargo fmt --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace
```

Expected: Exit 0, zero warnings, all tests pass (`25/25`).

- [ ] **Step 6: Commit**

Never stage `.atl/` or `odd/`.

```powershell
git add Cargo.toml Cargo.lock crates/haptics-hal/
git commit -m "feat(hal): add haptics-hal crate, MonotonicClock, and deterministic mocks"
```

---

### Task 2: HID++ `0x19b0` Handshake, RX Filtering, Backoff & `HidppMx4Sink` (TDD)

**Files:**
- Create: `crates/haptics-hal/tests/hid_handshake_tests.rs`
- Create: `crates/haptics-hal/src/hid/mod.rs`
- Create: `crates/haptics-hal/src/hid/handshake.rs`
- Create: `crates/haptics-hal/src/hid/sink.rs`
- Modify: `crates/haptics-hal/src/lib.rs`

- [ ] **Step 1: Write the failing tests in `crates/haptics-hal/tests/hid_handshake_tests.rs`**

```rust
use std::collections::VecDeque;

use haptics_core::hidpp::{
    DEFAULT_SW_ID, FEATURE_HAPTIC_FEEDBACK, FEATURE_IROOT, LONG_REPORT_LEN, REPORT_ID_LONG,
};
use haptics_core::ports::{ConnectionState, HapticError, HapticSink, TransportKind};
use haptics_hal::hid::{
    probe_mx4, BackoffSchedule, HidTransport, HidppMx4Sink, BOLT_DEVICE_INDICES,
};

struct FakeTransport {
    kind: TransportKind,
    written: Vec<[u8; LONG_REPORT_LEN]>,
    rx_queue: VecDeque<[u8; LONG_REPORT_LEN]>,
    fail_writes: bool,
}

impl FakeTransport {
    fn new(kind: TransportKind, rx_items: Vec<[u8; LONG_REPORT_LEN]>) -> Self {
        Self {
            kind,
            written: Vec::new(),
            rx_queue: rx_items.into(),
            fail_writes: false,
        }
    }
}

impl HidTransport for FakeTransport {
    fn write_report(&mut self, report: &[u8; LONG_REPORT_LEN]) -> Result<(), HapticError> {
        if self.fail_writes {
            return Err(HapticError::DeviceIo("simulated disconnect".to_owned()));
        }
        self.written.push(*report);
        Ok(())
    }

    fn read_report(&mut self, _timeout_ms: i32) -> Result<Option<[u8; LONG_REPORT_LEN]>, HapticError> {
        Ok(self.rx_queue.pop_front())
    }

    fn transport_kind(&self) -> TransportKind {
        self.kind
    }

    fn candidate_device_indices(&self) -> &'static [u8] {
        match self.kind {
            TransportKind::LogiBolt => BOLT_DEVICE_INDICES,
            TransportKind::BluetoothLe => &[0xff],
        }
    }
}

fn frame(dev: u8, feat: u8, fn_sw: u8, params: &[u8]) -> [u8; LONG_REPORT_LEN] {
    let mut buf = [0u8; LONG_REPORT_LEN];
    buf[0] = REPORT_ID_LONG;
    buf[1] = dev;
    buf[2] = feat;
    buf[3] = fn_sw;
    buf[4..4 + params.len()].copy_from_slice(params);
    buf
}

#[test]
fn bolt_probe_skips_empty_slot_filters_noise_and_preserves_flags() {
    let noise = frame(0x02, 0x05, 0x01, &[0xaa]);
    let slot1_unsupported = frame(0x01, 0x00, DEFAULT_SW_ID, &[0x00]);
    let slot2_found = frame(0x02, 0x00, DEFAULT_SW_ID, &[0x0b]);
    let caps = frame(0x02, 0x0b, DEFAULT_SW_ID, &[0x00, 0x01, 0x00, 0x3c, 0x08, 0x00, 0x7f, 0xff]);
    let cfg = frame(0x02, 0x0b, 0x10 | DEFAULT_SW_ID, &[0x82, 0x20]);
    let status = frame(0x02, 0x0b, 0x30 | DEFAULT_SW_ID, &[0x00]);

    let transport = FakeTransport::new(
        TransportKind::LogiBolt,
        vec![slot1_unsupported, noise, slot2_found, caps, cfg, status],
    );
    let (mut sink, session) = probe_mx4(transport).expect("MX4 should be discovered on slot 2");

    assert_eq!(session.device_index, 0x02);
    assert_eq!(session.feature_index, 0x0b);
    assert_eq!(session.capabilities.waveform_bitmask, 0x7fff);
    assert_eq!(session.config.flags, 0x82);
    assert!(session.status.ready);

    assert!(sink.set_device_config(true, 60).is_ok());
    let last_write = sink.transport().written.last().expect("set_configuration write");
    assert_eq!(&last_write[0..6], &[0x11, 0x02, 0x0b, 0x2f, 0x83, 60]);
    assert_eq!(FEATURE_IROOT, 0x0000);
    assert_eq!(FEATURE_HAPTIC_FEEDBACK, 0x19b0);
}

#[test]
fn play_and_write_error_transition_sink_cleanly_without_panic() {
    let mut transport = FakeTransport::new(TransportKind::BluetoothLe, Vec::new());
    let found = frame(0xff, 0x00, DEFAULT_SW_ID, &[0x0b]);
    let caps = frame(0xff, 0x0b, DEFAULT_SW_ID, &[0x00, 0x01, 0x00, 0x3c, 0x08, 0x00, 0x7f, 0xff]);
    let cfg = frame(0xff, 0x0b, 0x10 | DEFAULT_SW_ID, &[0x01, 0x50]);
    let status = frame(0xff, 0x0b, 0x30 | DEFAULT_SW_ID, &[0x00]);
    transport.rx_queue = vec![found, caps, cfg, status].into();

    let (mut sink, session) = probe_mx4(transport).expect("BLE probe");
    assert!(sink.play_waveform(4).is_ok());
    assert_eq!(
        &sink.transport().written.last().expect("play write")[0..6],
        &[0x11, 0xff, 0x0b, 0x4f, 0x04, 0x00]
    );

    let mut disconnected = HidppMx4Sink::new(
        FakeTransport {
            kind: TransportKind::BluetoothLe,
            written: Vec::new(),
            rx_queue: VecDeque::new(),
            fail_writes: true,
        },
        session,
    );
    assert!(matches!(
        disconnected.play_waveform(1),
        Err(HapticError::DeviceIo(_))
    ));
    assert_eq!(disconnected.connection_state(), ConnectionState::Disconnected);
}

#[test]
fn backoff_schedule_steps_1s_2s_5s_and_resets() {
    let mut backoff = BackoffSchedule::new();
    assert_eq!(backoff.next_delay_ms(), 1_000);
    assert_eq!(backoff.next_delay_ms(), 2_000);
    assert_eq!(backoff.next_delay_ms(), 5_000);
    assert_eq!(backoff.next_delay_ms(), 5_000);
    backoff.reset();
    assert_eq!(backoff.next_delay_ms(), 1_000);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --package haptics-hal --test hid_handshake_tests`
Expected: FAIL with unresolved import `haptics_hal::hid`.

- [ ] **Step 3: Create `hid/mod.rs`, `hid/handshake.rs`, `hid/sink.rs`, and export `pub mod hid;` in `src/lib.rs`**

`crates/haptics-hal/src/hid/mod.rs`:

```rust
mod handshake;
mod sink;

use haptics_core::hidpp::LongReport;
use haptics_core::ports::{HapticError, TransportKind};

pub use handshake::{probe_mx4, BackoffSchedule, Mx4Session, BOLT_DEVICE_INDICES};
pub use sink::HidppMx4Sink;

/// Raw HID transport abstraction decoupling HID++ protocol orchestration from `hidapi`.
pub trait HidTransport {
    fn write_report(&mut self, report: &LongReport) -> Result<(), HapticError>;
    fn read_report(&mut self, timeout_ms: i32) -> Result<Option<LongReport>, HapticError>;
    fn transport_kind(&self) -> TransportKind;
    fn candidate_device_indices(&self) -> &'static [u8];
}
```

`crates/haptics-hal/src/hid/handshake.rs`:

```rust
use haptics_core::hidpp::codec::{
    decode_capabilities, decode_configuration, decode_get_feature, decode_haptic_status,
    encode_get_capabilities, encode_get_configuration, encode_get_feature,
    encode_get_haptic_status,
};
use haptics_core::hidpp::{
    HapticCapabilities, HapticConfig, HapticStatus, HidppError, LongReport, DEFAULT_SW_ID,
    ERROR_FEATURE_SLOT, FEATURE_HAPTIC_FEEDBACK, FN_GET_CAPABILITIES, FN_GET_CONFIGURATION,
    FN_GET_HAPTIC_STATUS,
};
use haptics_core::ports::{HapticError, TransportKind};

use crate::hid::{HidTransport, HidppMx4Sink};

pub const BOLT_DEVICE_INDICES: &[u8] = &[0x01, 0x02, 0x03, 0x04, 0x05, 0x06];
const PROBE_TIMEOUT_MS: i32 = 150;
const MAX_SKIPPED_FRAMES: usize = 16;
const BACKOFF_STEPS_MS: [u64; 3] = [1_000, 2_000, 5_000];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mx4Session {
    pub transport_kind: TransportKind,
    pub device_index: u8,
    pub feature_index: u8,
    pub capabilities: HapticCapabilities,
    pub config: HapticConfig,
    pub status: HapticStatus,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BackoffSchedule {
    attempt: usize,
}

impl BackoffSchedule {
    #[must_use]
    pub fn new() -> Self {
        Self { attempt: 0 }
    }

    pub fn next_delay_ms(&mut self) -> u64 {
        let idx = self.attempt.min(BACKOFF_STEPS_MS.len() - 1);
        self.attempt = self.attempt.saturating_add(1);
        BACKOFF_STEPS_MS[idx]
    }

    pub fn reset(&mut self) {
        self.attempt = 0;
    }
}

/// Probes candidate device indices over `transport` for HID++ `0x19b0` (`hapticFeedback`).
pub fn probe_mx4<T: HidTransport>(mut transport: T) -> Result<(HidppMx4Sink<T>, Mx4Session), HapticError> {
    let candidates = transport.candidate_device_indices();
    for &dev_idx in candidates {
        if let Some(session) = try_probe_slot(&mut transport, dev_idx)? {
            return Ok((HidppMx4Sink::new(transport, session), session));
        }
    }
    Err(HapticError::Disconnected)
}

fn try_probe_slot<T: HidTransport>(
    transport: &mut T,
    dev_idx: u8,
) -> Result<Option<Mx4Session>, HapticError> {
    let req = encode_get_feature(dev_idx, FEATURE_HAPTIC_FEEDBACK, DEFAULT_SW_ID);
    let resp = transact(transport, &req, dev_idx, 0x00, 0x00)?;
    let feat_idx = match decode_get_feature(&resp, FEATURE_HAPTIC_FEEDBACK) {
        Ok(idx) => idx,
        Err(HidppError::FeatureUnsupported(_) | HidppError::DeviceError(_)) => return Ok(None),
        Err(err) => return Err(map_hidpp_err(err)),
    };
    let caps_req = encode_get_capabilities(dev_idx, feat_idx, DEFAULT_SW_ID);
    let caps_resp = transact(transport, &caps_req, dev_idx, feat_idx, FN_GET_CAPABILITIES)?;
    let capabilities = decode_capabilities(&caps_resp).map_err(map_hidpp_err)?;

    let cfg_req = encode_get_configuration(dev_idx, feat_idx, DEFAULT_SW_ID);
    let cfg_resp = transact(transport, &cfg_req, dev_idx, feat_idx, FN_GET_CONFIGURATION)?;
    let config = decode_configuration(&cfg_resp).map_err(map_hidpp_err)?;

    let st_req = encode_get_haptic_status(dev_idx, feat_idx, DEFAULT_SW_ID);
    let st_resp = transact(transport, &st_req, dev_idx, feat_idx, FN_GET_HAPTIC_STATUS)?;
    let status = decode_haptic_status(&st_resp).map_err(map_hidpp_err)?;

    Ok(Some(Mx4Session {
        transport_kind: transport.transport_kind(),
        device_index: dev_idx,
        feature_index: feat_idx,
        capabilities,
        config,
        status,
    }))
}

fn transact<T: HidTransport>(
    transport: &mut T,
    req: &LongReport,
    dev_idx: u8,
    feat_idx: u8,
    fn_id: u8,
) -> Result<LongReport, HapticError> {
    transport.write_report(req)?;
    let expected_fn_sw = (fn_id << 4) | (DEFAULT_SW_ID & 0x0f);
    for _ in 0..MAX_SKIPPED_FRAMES {
        let Some(resp) = transport.read_report(PROBE_TIMEOUT_MS)? else {
            return Err(HapticError::Disconnected);
        };
        if matches_response(&resp, dev_idx, feat_idx, expected_fn_sw) {
            return Ok(resp);
        }
    }
    Err(HapticError::DeviceIo("no matching HID++ response".to_owned()))
}

fn matches_response(resp: &LongReport, dev_idx: u8, feat_idx: u8, fn_sw: u8) -> bool {
    if resp[1] != dev_idx {
        return false;
    }
    let is_error = resp[2] == ERROR_FEATURE_SLOT && resp[3] == feat_idx && resp[4] == fn_sw;
    is_error || (resp[2] == feat_idx && resp[3] == fn_sw)
}

fn map_hidpp_err(err: HidppError) -> HapticError {
    HapticError::DeviceIo(err.to_string())
}
```

`crates/haptics-hal/src/hid/sink.rs`:

```rust
use haptics_core::hidpp::codec::{encode_play_waveform, encode_set_configuration};
use haptics_core::hidpp::DEFAULT_SW_ID;
use haptics_core::ports::{ConnectionState, HapticError, HapticSink};

use crate::hid::{HidTransport, Mx4Session};

const MAX_DRAIN_FRAMES: usize = 8;

/// Direct HID++ 2.0 `0x19b0` haptic sink backed by any `HidTransport`.
pub struct HidppMx4Sink<T: HidTransport> {
    transport: T,
    session: Mx4Session,
    state: ConnectionState,
}

impl<T: HidTransport> HidppMx4Sink<T> {
    #[must_use]
    pub fn new(transport: T, session: Mx4Session) -> Self {
        Self {
            transport,
            session,
            state: ConnectionState::Connected(session.transport_kind),
        }
    }

    #[must_use]
    pub fn session(&self) -> Mx4Session {
        self.session
    }

    #[must_use]
    pub fn transport(&self) -> &T {
        &self.transport
    }

    fn record_io_result(&mut self, res: Result<(), HapticError>) -> Result<(), HapticError> {
        if let Err(err) = res {
            self.state = ConnectionState::Disconnected;
            return Err(err);
        }
        Ok(())
    }
}

impl<T: HidTransport> HapticSink for HidppMx4Sink<T> {
    fn play_waveform(&mut self, waveform_id: u8) -> Result<(), HapticError> {
        if self.state == ConnectionState::Disconnected {
            return Err(HapticError::Disconnected);
        }
        let report = encode_play_waveform(
            self.session.device_index,
            self.session.feature_index,
            DEFAULT_SW_ID,
            waveform_id,
        );
        let res = self.transport.write_report(&report);
        self.record_io_result(res)
    }

    fn drain_rx(&mut self) {
        if self.state == ConnectionState::Disconnected {
            return;
        }
        for _ in 0..MAX_DRAIN_FRAMES {
            match self.transport.read_report(0) {
                Ok(Some(_)) => {}
                Ok(None) => break,
                Err(_) => {
                    self.state = ConnectionState::Disconnected;
                    break;
                }
            }
        }
    }

    fn set_device_config(&mut self, enabled: bool, intensity: u8) -> Result<(), HapticError> {
        if self.state == ConnectionState::Disconnected {
            return Err(HapticError::Disconnected);
        }
        let updated = self
            .session
            .config
            .with_enabled_and_intensity(enabled, intensity);
        let report = encode_set_configuration(
            self.session.device_index,
            self.session.feature_index,
            DEFAULT_SW_ID,
            updated,
        );
        self.record_io_result(self.transport.write_report(&report))?;
        self.session.config = updated;
        Ok(())
    }

    fn connection_state(&self) -> ConnectionState {
        self.state
    }
}
```

`crates/haptics-hal/src/lib.rs`:

```rust
//! Platform HAL adapters and deterministic test doubles for MX Master 4 haptics.

pub mod clock;
pub mod hid;
pub mod mock;
```

- [ ] **Step 4: Verify formatting, Clippy, and tests**

Run:

```powershell
cargo fmt --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace
```

Expected: Exit 0, zero warnings, all tests pass (`28/28`).

- [ ] **Step 5: Commit**

```powershell
git add crates/haptics-hal/src/lib.rs crates/haptics-hal/src/hid/ crates/haptics-hal/tests/hid_handshake_tests.rs
git commit -m "feat(hid): add HID++ 0x19b0 handshake, RX filtering, and HidppMx4Sink"
```

---

### Task 3: Concrete `HidapiTransport` (`hidapi 2.6` `windows-native` + Vendor Discovery)

**Files:**
- Modify: `crates/haptics-hal/Cargo.toml`
- Create: `crates/haptics-hal/src/hid/hidapi_transport.rs`
- Modify: `crates/haptics-hal/src/hid/mod.rs`
- Modify: `crates/haptics-hal/tests/hid_handshake_tests.rs`

- [ ] **Step 1: Add `hidapi` dependency to `crates/haptics-hal/Cargo.toml`**

```toml
[target.'cfg(windows)'.dependencies]
hidapi = { version = "2.6", features = ["windows-native"] }

[target.'cfg(not(windows))'.dependencies]
hidapi = "2.6"
```

- [ ] **Step 2: Add failing discovery tests to `crates/haptics-hal/tests/hid_handshake_tests.rs`**

Append at the bottom of `crates/haptics-hal/tests/hid_handshake_tests.rs`:

```rust
#[test]
fn discovery_filters_logitech_hidpp_usage_pages_and_classifies_transport() {
    use haptics_hal::hid::{classify_transport, is_hidpp_candidate};

    assert!(is_hidpp_candidate(0x046d, 0xff00));
    assert!(is_hidpp_candidate(0x046d, 0xff43));
    assert!(!is_hidpp_candidate(0x046d, 0x0001));
    assert!(!is_hidpp_candidate(0x1234, 0xff00));

    assert_eq!(classify_transport(0xc548), TransportKind::LogiBolt);
    assert_eq!(classify_transport(0xb042), TransportKind::BluetoothLe);
}
```

- [ ] **Step 3: Run test to verify it fails**

Run: `cargo test --package haptics-hal --test hid_handshake_tests`
Expected: FAIL with unresolved imports `classify_transport` and `is_hidpp_candidate`.

- [ ] **Step 4: Create `crates/haptics-hal/src/hid/hidapi_transport.rs` and export from `hid/mod.rs`**

`crates/haptics-hal/src/hid/hidapi_transport.rs`:

```rust
use hidapi::{HidApi, HidDevice, HidError};

use haptics_core::hidpp::{LongReport, LONG_REPORT_LEN};
use haptics_core::ports::{HapticError, TransportKind};

use crate::hid::{probe_mx4, HidTransport, HidppMx4Sink, Mx4Session, BOLT_DEVICE_INDICES};

pub const LOGITECH_VID: u16 = 0x046d;
pub const LOGI_BOLT_PID: u16 = 0xc548;
pub const USAGE_PAGE_HIDPP_LONG: u16 = 0xff00;
pub const USAGE_PAGE_HIDPP_ALT: u16 = 0xff43;

#[must_use]
pub fn is_hidpp_candidate(vendor_id: u16, usage_page: u16) -> bool {
    vendor_id == LOGITECH_VID
        && (usage_page == USAGE_PAGE_HIDPP_LONG || usage_page == USAGE_PAGE_HIDPP_ALT)
}

#[must_use]
pub fn classify_transport(product_id: u16) -> TransportKind {
    if product_id == LOGI_BOLT_PID {
        TransportKind::LogiBolt
    } else {
        TransportKind::BluetoothLe
    }
}

/// Concrete Raw HID transport backed by `hidapi` (`windows-native` on Windows).
pub struct HidapiTransport {
    device: HidDevice,
    kind: TransportKind,
}

impl HidapiTransport {
    pub fn open_candidates() -> Result<Vec<Self>, HapticError> {
        let api = HidApi::new().map_err(|err| map_open_error(&err))?;
        let mut out = Vec::new();
        let mut last_err = None;
        for info in api.device_list() {
            if !is_hidpp_candidate(info.vendor_id(), info.usage_page()) {
                continue;
            }
            match info.open_device(&api) {
                Ok(device) => out.push(Self {
                    device,
                    kind: classify_transport(info.product_id()),
                }),
                Err(err) => last_err = Some(map_open_error(&err)),
            }
        }
        if out.is_empty() {
            return Err(last_err.unwrap_or(HapticError::Disconnected));
        }
        Ok(out)
    }
}

impl HidTransport for HidapiTransport {
    fn write_report(&mut self, report: &LongReport) -> Result<(), HapticError> {
        let written = self
            .device
            .write(report)
            .map_err(|err| HapticError::DeviceIo(err.to_string()))?;
        if written == 0 {
            return Err(HapticError::Disconnected);
        }
        Ok(())
    }

    fn read_report(&mut self, timeout_ms: i32) -> Result<Option<LongReport>, HapticError> {
        let mut buf = [0u8; LONG_REPORT_LEN];
        let read = self
            .device
            .read_timeout(&mut buf, timeout_ms)
            .map_err(|err| HapticError::DeviceIo(err.to_string()))?;
        if read == 0 {
            return Ok(None);
        }
        Ok(Some(buf))
    }

    fn transport_kind(&self) -> TransportKind {
        self.kind
    }

    fn candidate_device_indices(&self) -> &'static [u8] {
        match self.kind {
            TransportKind::LogiBolt => BOLT_DEVICE_INDICES,
            TransportKind::BluetoothLe => &[0xff],
        }
    }
}

/// Enumerates Logitech HID++ interfaces and opens the first responding MX Master 4.
pub fn open_mx4_sink() -> Result<(HidppMx4Sink<HidapiTransport>, Mx4Session), HapticError> {
    let candidates = HidapiTransport::open_candidates()?;
    let mut last_err = HapticError::Disconnected;
    for transport in candidates {
        match probe_mx4(transport) {
            Ok(pair) => return Ok(pair),
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

fn map_open_error(err: &HidError) -> HapticError {
    let msg = err.to_string();
    let lower = msg.to_lowercase();
    if lower.contains("permission") || lower.contains("access") || lower.contains("denied") {
        return HapticError::PermissionDenied(permission_hint(&msg));
    }
    HapticError::DeviceIo(msg)
}

#[cfg(target_os = "linux")]
fn permission_hint(msg: &str) -> String {
    format!("{msg} (add a udev rule with TAG+=\"uaccess\" for Logitech VID 0x046d on hidraw*)")
}

#[cfg(target_os = "windows")]
fn permission_hint(msg: &str) -> String {
    format!("{msg} (close Logi Options+ if it holds exclusive access to the HID++ node)")
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn permission_hint(msg: &str) -> String {
    msg.to_owned()
}
```

`crates/haptics-hal/src/hid/mod.rs`:

```rust
mod handshake;
mod hidapi_transport;
mod sink;

use haptics_core::hidpp::LongReport;
use haptics_core::ports::{HapticError, TransportKind};

pub use handshake::{probe_mx4, BackoffSchedule, Mx4Session, BOLT_DEVICE_INDICES};
pub use hidapi_transport::{
    classify_transport, is_hidpp_candidate, open_mx4_sink, HidapiTransport, LOGITECH_VID,
    LOGI_BOLT_PID, USAGE_PAGE_HIDPP_ALT, USAGE_PAGE_HIDPP_LONG,
};
pub use sink::HidppMx4Sink;

/// Raw HID transport abstraction decoupling HID++ protocol orchestration from `hidapi`.
pub trait HidTransport {
    fn write_report(&mut self, report: &LongReport) -> Result<(), HapticError>;
    fn read_report(&mut self, timeout_ms: i32) -> Result<Option<LongReport>, HapticError>;
    fn transport_kind(&self) -> TransportKind;
    fn candidate_device_indices(&self) -> &'static [u8];
}
```

- [ ] **Step 5: Verify formatting, Clippy, and tests**

Run:

```powershell
cargo fmt --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace
```

Expected: Exit 0, zero warnings (confirming `hidapi 2.6` `windows-native` compiles cleanly on `x86_64-pc-windows-gnu`), all tests pass (`29/29`).

- [ ] **Step 6: Commit**

```powershell
git add Cargo.lock crates/haptics-hal/Cargo.toml crates/haptics-hal/src/hid/ crates/haptics-hal/tests/hid_handshake_tests.rs
git commit -m "feat(hid): add hidapi transport and MX Master 4 vendor-page discovery"
```

---

### Task 4: Zero-Allocation PCM Decoder & Windows WASAPI Loopback (TDD)

**Files:**
- Modify: `crates/haptics-hal/Cargo.toml`
- Create: `crates/haptics-hal/tests/pcm_decode_tests.rs`
- Create: `crates/haptics-hal/src/audio/mod.rs`
- Create: `crates/haptics-hal/src/audio/pcm.rs`
- Create: `crates/haptics-hal/src/audio/process_lookup.rs`
- Create: `crates/haptics-hal/src/audio/wasapi_source.rs`
- Modify: `crates/haptics-hal/src/lib.rs`

- [ ] **Step 1: Add Windows audio dependencies to `crates/haptics-hal/Cargo.toml`**

Extend `[target.'cfg(windows)'.dependencies]`:

```toml
[target.'cfg(windows)'.dependencies]
hidapi = { version = "2.6", features = ["windows-native"] }
wasapi = "0.22"
windows-sys = { version = "0.59", features = ["Win32_Foundation", "Win32_System_Diagnostics_ToolHelp"] }
```

- [ ] **Step 2: Write the failing PCM decoding tests in `crates/haptics-hal/tests/pcm_decode_tests.rs`**

```rust
use haptics_hal::audio::pcm::{decode_f32_le_into, decode_i16_le_into};

#[test]
fn decodes_f32_le_bytes_and_ignores_trailing_partial_bytes() {
    let mut raw = Vec::new();
    raw.extend_from_slice(&0.5_f32.to_le_bytes());
    raw.extend_from_slice(&(-0.25_f32).to_le_bytes());
    raw.extend_from_slice(&[0xaa, 0xbb]);

    let mut out = [0.0f32; 4];
    let count = decode_f32_le_into(&raw, &mut out);
    assert_eq!(count, 2);
    assert!((out[0] - 0.5).abs() < f32::EPSILON);
    assert!((out[1] + 0.25).abs() < f32::EPSILON);
}

#[test]
fn decodes_i16_le_bytes_and_respects_output_capacity() {
    let mut raw = Vec::new();
    raw.extend_from_slice(&i16::MAX.to_le_bytes());
    raw.extend_from_slice(&i16::MIN.to_le_bytes());
    raw.extend_from_slice(&0_i16.to_le_bytes());

    let mut out = [0.0f32; 2];
    let count = decode_i16_le_into(&raw, &mut out);
    assert_eq!(count, 2);
    assert!(out[0] > 0.99 && out[0] <= 1.0);
    assert!((out[1] + 1.0).abs() < 0.001);
}
```

- [ ] **Step 3: Run test to verify it fails**

Run: `cargo test --package haptics-hal --test pcm_decode_tests`
Expected: FAIL with unresolved import `haptics_hal::audio`.

- [ ] **Step 4: Create `audio/pcm.rs`, `audio/process_lookup.rs`, `audio/wasapi_source.rs`, `audio/mod.rs`, and export `pub mod audio;` in `src/lib.rs`**

`crates/haptics-hal/src/audio/pcm.rs`:

```rust
/// Decodes little-endian `f32` PCM bytes into `out` without allocating.
/// Trailing partial bytes (< 4 bytes) and samples beyond `out.len()` are ignored.
pub fn decode_f32_le_into(bytes: &[u8], out: &mut [f32]) -> usize {
    let mut written = 0usize;
    for chunk in bytes.chunks_exact(4) {
        if written == out.len() {
            break;
        }
        let sample = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        out[written] = if sample.is_finite() { sample } else { 0.0 };
        written += 1;
    }
    written
}

/// Decodes little-endian `i16` PCM bytes into normalized `f32` samples without allocating.
pub fn decode_i16_le_into(bytes: &[u8], out: &mut [f32]) -> usize {
    let scale = 1.0 / 32_768.0_f32;
    let mut written = 0usize;
    for chunk in bytes.chunks_exact(2) {
        if written == out.len() {
            break;
        }
        let sample = i16::from_le_bytes([chunk[0], chunk[1]]);
        out[written] = (f32::from(sample) * scale).clamp(-1.0, 1.0);
        written += 1;
    }
    written
}
```

`crates/haptics-hal/src/audio/process_lookup.rs`:

```rust
use core::mem::size_of;

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

/// Resolves the first running process ID matching `executable` (case-insensitive).
#[must_use]
pub fn find_pid_by_executable(executable: &str) -> Option<u32> {
    let target = executable.to_lowercase();
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return None;
    }

    let mut entry: PROCESSENTRY32W = unsafe { core::mem::zeroed() };
    entry.dwSize = u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(0);
    let found = scan_snapshot(snapshot, &mut entry, &target);
    unsafe {
        CloseHandle(snapshot);
    }
    found
}

fn scan_snapshot(
    snapshot: windows_sys::Win32::Foundation::HANDLE,
    entry: &mut PROCESSENTRY32W,
    target_lower: &str,
) -> Option<u32> {
    let mut ok = unsafe { Process32FirstW(snapshot, entry) };
    while ok != 0 {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
        if name == target_lower {
            return Some(entry.th32ProcessID);
        }
        ok = unsafe { Process32NextW(snapshot, entry) };
    }
    None
}
```

`crates/haptics-hal/src/audio/wasapi_source.rs`:

```rust
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use haptics_core::engine::AudioProducer;
use haptics_core::ports::{AudioSource, AudioTarget, HapticError};
use wasapi::{
    initialize_mta, AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat,
};

use crate::audio::pcm::decode_f32_le_into;
use crate::audio::process_lookup::find_pid_by_executable;

const CAPTURE_SAMPLE_RATE: usize = 48_000;
const CAPTURE_CHANNELS: usize = 2;
const EVENT_WAIT_TIMEOUT_MS: u32 = 50;
const BUFFER_DURATION_HNS: i64 = 100_000;
const SCRATCH_FRAMES: usize = 2048;

/// Windows WASAPI event-driven loopback capture supporting system output and per-process targets.
pub struct WasapiLoopbackSource {
    producer: Option<AudioProducer>,
    stop_flag: Arc<AtomicBool>,
    handle: Option<JoinHandle<Option<AudioProducer>>>,
}

impl WasapiLoopbackSource {
    #[must_use]
    pub fn new(producer: AudioProducer) -> Self {
        Self {
            producer: Some(producer),
            stop_flag: Arc::new(AtomicBool::new(false)),
            handle: None,
        }
    }

    #[must_use]
    pub fn sample_rate(&self) -> f32 {
        CAPTURE_SAMPLE_RATE as f32
    }
}

impl AudioSource for WasapiLoopbackSource {
    fn start(&mut self, target: &AudioTarget) -> Result<(), HapticError> {
        self.stop();
        let mut producer = self
            .producer
            .take()
            .ok_or_else(|| HapticError::AudioUnavailable("audio producer unavailable".to_owned()))?;
        let target_owned = target.clone();
        let stop_flag = Arc::clone(&self.stop_flag);
        stop_flag.store(false, Ordering::Release);

        let handle = thread::Builder::new()
            .name("mx4-wasapi-loopback".to_owned())
            .spawn(move || {
                capture_supervisor(&mut producer, &target_owned, &stop_flag);
                Some(producer)
            })
            .map_err(|err| HapticError::AudioUnavailable(err.to_string()))?;
        self.handle = Some(handle);
        Ok(())
    }

    fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            if let Ok(Some(producer)) = handle.join() {
                self.producer = Some(producer);
            }
        }
    }
}

impl Drop for WasapiLoopbackSource {
    fn drop(&mut self) {
        self.stop();
    }
}

fn capture_supervisor(producer: &mut AudioProducer, target: &AudioTarget, stop: &AtomicBool) {
    let _ = initialize_mta();
    while !stop.load(Ordering::Acquire) {
        if capture_session(producer, target, stop).is_err() {
            thread::sleep(Duration::from_millis(500));
        }
    }
}

fn open_client(target: &AudioTarget) -> Result<AudioClient, HapticError> {
    match target {
        AudioTarget::SystemOutput => {
            let enumerator = DeviceEnumerator::new().map_err(map_wasapi)?;
            let device = enumerator
                .get_default_device(&Direction::Render)
                .map_err(map_wasapi)?;
            device.get_iaudioclient().map_err(map_wasapi)
        }
        AudioTarget::Process { executable } => {
            let pid = find_pid_by_executable(executable).ok_or_else(|| {
                HapticError::AudioUnavailable(format!("process not found: {executable}"))
            })?;
            AudioClient::new_application_loopback_client(pid, true).map_err(map_wasapi)
        }
    }
}

fn capture_session(
    producer: &mut AudioProducer,
    target: &AudioTarget,
    stop: &AtomicBool,
) -> Result<(), HapticError> {
    let mut client = open_client(target)?;
    let format = WaveFormat::new(
        32,
        32,
        &SampleType::Float,
        CAPTURE_SAMPLE_RATE,
        CAPTURE_CHANNELS,
        None,
    );
    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: BUFFER_DURATION_HNS,
    };
    client
        .initialize_client(&format, &Direction::Capture, &mode)
        .map_err(map_wasapi)?;
    let event = client.set_get_eventhandle().map_err(map_wasapi)?;
    let capture = client.get_audiocaptureclient().map_err(map_wasapi)?;
    client.start_stream().map_err(map_wasapi)?;

    let frame_bytes = CAPTURE_CHANNELS * 4;
    let mut raw = vec![0u8; SCRATCH_FRAMES * frame_bytes];
    let mut decoded = vec![0.0f32; SCRATCH_FRAMES * CAPTURE_CHANNELS];

    while !stop.load(Ordering::Acquire) {
        if event.wait_for_event(EVENT_WAIT_TIMEOUT_MS).is_err() {
            continue;
        }
        let (frames, _) = capture.read_from_device(&mut raw).map_err(map_wasapi)?;
        let valid_bytes = frames as usize * frame_bytes;
        let count = decode_f32_le_into(&raw[..valid_bytes], &mut decoded);
        let _ = producer.push_interleaved(&decoded[..count], CAPTURE_CHANNELS);
    }
    let _ = client.stop_stream();
    Ok(())
}

fn map_wasapi(err: impl core::fmt::Display) -> HapticError {
    HapticError::AudioUnavailable(err.to_string())
}
```

*(Implementation note: `wasapi 0.22` minor API signatures — e.g., `Direction::Render` vs `&Direction::Render`, `SampleType::Float` vs `&SampleType::Float`, `initialize_client` argument count — should be matched exactly against the resolved `wasapi 0.22` compiler signatures during Task 4 with zero warnings.)*

`crates/haptics-hal/src/audio/mod.rs`:

```rust
pub mod pcm;

#[cfg(windows)]
pub mod process_lookup;
#[cfg(windows)]
pub mod wasapi_source;

#[cfg(windows)]
pub use wasapi_source::WasapiLoopbackSource;
```

`crates/haptics-hal/src/lib.rs`:

```rust
//! Platform HAL adapters and deterministic test doubles for MX Master 4 haptics.

pub mod audio;
pub mod clock;
pub mod hid;
pub mod mock;
```

- [ ] **Step 5: Verify formatting, Clippy, and tests**

Run:

```powershell
cargo fmt --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace
```

Expected: Exit 0, zero warnings, all tests pass (`31/31`).

- [ ] **Step 6: Commit**

```powershell
git add Cargo.lock crates/haptics-hal/Cargo.toml crates/haptics-hal/src/lib.rs crates/haptics-hal/src/audio/ crates/haptics-hal/tests/pcm_decode_tests.rs
git commit -m "feat(audio): add zero-alloc PCM decoder and Windows WASAPI loopback source"
```

---

### Task 5: `haptics-cli` Diagnostic & Live Bridge (`probe`, `play`, `bench`, `listen`)

**Files:**
- Modify: `Cargo.toml`
- Create: `crates/haptics-cli/Cargo.toml`
- Create: `crates/haptics-cli/src/main.rs`
- Create: `crates/haptics-cli/src/commands.rs`

- [ ] **Step 1: Add `"crates/haptics-cli"` to root `Cargo.toml` and create `crates/haptics-cli/Cargo.toml`**

Root `Cargo.toml` (`members`):

```toml
members = ["crates/haptics-core", "crates/haptics-hal", "crates/haptics-cli"]
```

`crates/haptics-cli/Cargo.toml`:

```toml
[package]
name = "haptics-cli"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
haptics-core = { path = "../haptics-core" }
haptics-hal = { path = "../haptics-hal" }

[lints]
workspace = true
```

- [ ] **Step 2: Create `crates/haptics-cli/src/commands.rs` and `crates/haptics-cli/src/main.rs`**

`crates/haptics-cli/src/commands.rs`:

```rust
use std::sync::Arc;
use std::time::Instant;

use haptics_core::config::{AtomicConfig, DspParams};
use haptics_core::engine::{audio_ring, HapticsWorker, BLOCK_SIZE};
use haptics_core::ports::{HapticError, HapticSink, TransportKind};
use haptics_hal::clock::MonotonicClock;
use haptics_hal::hid::open_mx4_sink;
use haptics_hal::mock::{MockHapticSink, SyntheticAudioSource};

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
    println!("Waveform mask: 0x{:04x}", session.capabilities.waveform_bitmask);
    println!("Waveforms:     {:?}", session.capabilities.supported_waveforms());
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
        MonotonicClock::new(),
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
    use std::time::Duration;

    use haptics_core::ports::{AudioSource, AudioTarget};
    use haptics_hal::audio::WasapiLoopbackSource;

    let (mut sink, session) = open_mx4_sink()?;
    sink.set_device_config(true, opts.intensity)?;
    let params = DspParams {
        lowpass_hz: opts.lowpass_hz,
        threshold: opts.threshold,
        cooldown_ms: opts.cooldown_ms,
        intensity: opts.intensity,
        ..DspParams::default()
    };
    let config = Arc::new(AtomicConfig::new(params));
    let (producer, consumer) = audio_ring(48_000);
    let mut source = WasapiLoopbackSource::new(producer);
    let target = match opts.process {
        Some(executable) => AudioTarget::Process { executable },
        None => AudioTarget::SystemOutput,
    };
    source.start(&target)?;
    println!(
        "Listening on {:?} -> MX Master 4 {:?} (slot 0x{:02x}). Press Ctrl+C to stop.",
        target, session.transport_kind, session.feature_index
    );

    let mut worker = HapticsWorker::new(consumer, sink, config, MonotonicClock::new(), 48_000.0, 8);
    let deadline = opts
        .duration_secs
        .map(|s| Instant::now() + Duration::from_secs(s));
    while deadline.is_none_or(|d| Instant::now() < d) {
        if let Some(ev) = worker.poll_once() {
            println!("Pulse: {:?} waveform=0x{:02x} strength={:.3}", ev.level, ev.waveform_id, ev.strength);
        } else {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    source.stop();
    Ok(())
}

#[cfg(not(windows))]
pub fn run_listen(_opts: ListenOptions) -> Result<(), HapticError> {
    Err(HapticError::AudioUnavailable(
        "live audio capture is implemented for Windows WASAPI in Phase 2".to_owned(),
    ))
}
```

`crates/haptics-cli/src/main.rs`:

```rust
mod commands;

use std::process::ExitCode;

use commands::{run_bench, run_listen, run_play, run_probe, ListenOptions};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = dispatch(&args);
    if let Err(err) = result {
        eprintln!("error: {err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn dispatch(args: &[String]) -> Result<(), String> {
    let Some(cmd) = args.first().map(String::as_str) else {
        print_usage();
        return Ok(());
    };
    match cmd {
        "probe" => run_probe().map_err(|e| e.to_string()),
        "play" => parse_and_play(&args[1..]),
        "bench" => parse_and_bench(&args[1..]),
        "listen" => parse_and_listen(&args[1..]),
        _ => Err(format!("unknown command '{cmd}'")),
    }
}

fn parse_and_play(args: &[String]) -> Result<(), String> {
    let id_str = args.first().ok_or("missing <waveform_id>")?;
    let waveform_id = id_str.parse::<u8>().map_err(|_| "invalid waveform_id")?;
    let intensity = flag_value(args, "--intensity")
        .map(|v| v.parse::<u8>().map_err(|_| "invalid --intensity"))
        .transpose()?;
    run_play(waveform_id, intensity).map_err(|e| e.to_string())
}

fn parse_and_bench(args: &[String]) -> Result<(), String> {
    let blocks = flag_value(args, "--blocks")
        .map(|v| v.parse::<usize>().map_err(|_| "invalid --blocks"))
        .transpose()?
        .unwrap_or(1_000);
    run_bench(blocks).map_err(|e| e.to_string())
}

fn parse_and_listen(args: &[String]) -> Result<(), String> {
    let defaults = ListenOptions::default();
    let opts = ListenOptions {
        process: flag_value(args, "--process").map(str::to_owned),
        lowpass_hz: parse_flag(args, "--lowpass")?.unwrap_or(defaults.lowpass_hz),
        threshold: parse_flag(args, "--threshold")?.unwrap_or(defaults.threshold),
        cooldown_ms: parse_flag(args, "--cooldown")?.unwrap_or(defaults.cooldown_ms),
        intensity: parse_flag(args, "--intensity")?.unwrap_or(defaults.intensity),
        duration_secs: parse_flag(args, "--duration-secs")?,
    };
    run_listen(opts).map_err(|e| e.to_string())
}

fn parse_flag<T: std::str::FromStr>(args: &[String], flag: &str) -> Result<Option<T>, String> {
    flag_value(args, flag)
        .map(|v| v.parse::<T>().map_err(|_| format!("invalid {flag}")))
        .transpose()
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].as_str())
}

fn print_usage() {
    println!("Usage:");
    println!("  haptics-cli probe");
    println!("  haptics-cli play <waveform_id> [--intensity <0..100>]");
    println!("  haptics-cli bench [--blocks <n>]");
    println!(
        "  haptics-cli listen [--process <exe>] [--lowpass <hz>] [--threshold <f32>] [--cooldown <ms>] [--intensity <0..100>] [--duration-secs <n>]"
    );
}
```

- [ ] **Step 3: Verify formatting, Clippy, workspace tests, and benchmark**

Run:

```powershell
cargo fmt --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace; cargo run -p haptics-cli -- bench --blocks 1000
```

Expected: Exit 0, zero warnings, all tests pass (`31/31`), `bench` prints average well below `1000 us/block`.

- [ ] **Step 4: Commit**

```powershell
git add Cargo.toml Cargo.lock crates/haptics-cli/
git commit -m "feat(cli): add haptics-cli probe, play, bench, and live listen commands"
```

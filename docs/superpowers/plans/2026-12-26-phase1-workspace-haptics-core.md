# Phase 1 — Workspace, Quality Guardrails & haptics-core Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use Orca `/orchestration` (`--agent opencode --model opencode-go/deepseek-v4.1-flash --effort max`) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bootstrap the Cargo workspace with automated Clean Code and complexity guardrails, then implement the pure, zero-OS-dependency `haptics-core` crate (ports, lock-free `AtomicConfig`, O(1) Biquad + dual-envelope onset DSP, HID++ 2.0 `0x19b0` wire codec, and SPSC ring buffer worker engine) using strict TDD.

**Architecture:** Hexagonal domain crate (`crates/haptics-core`) isolated from all OS, HID, audio, filesystem, and UI libraries. Every hot-path DSP sample executes in O(1) time with zero heap allocations and zero locks; configuration flows from control plane to DSP worker via `AtomicConfig`; audio frames cross threads through a preallocated `ringbuf::HeapRb<f32>` SPSC ring buffer.

**Tech Stack:** Rust 2021 (`stable-x86_64-pc-windows-msvc` on Windows), Cargo Workspace, `ringbuf = "0.4"`, `.editorconfig`, `rustfmt.toml`, `clippy.toml` (`cognitive-complexity-threshold = 10`, `too-many-lines-threshold = 40`).

---

## File Structure Map

```text
my-game-haptics/
├── .editorconfig                                    # Cross-platform UTF-8/LF/indentation rules
├── .gitignore                                       # Ignores /target and OS temp files
├── rustfmt.toml                                     # Canonical Rust formatting (LF, width 100)
├── clippy.toml                                      # cognitive-complexity <= 10, lines <= 40
├── Cargo.toml                                       # Workspace root + [workspace.lints.clippy]
└── crates/
    └── haptics-core/
        ├── Cargo.toml                               # Pure deps only (ringbuf = "0.4")
        ├── src/
        │   ├── lib.rs                               # Public crate exports (~20 lines)
        │   ├── ports.rs                             # Core domain value types + traits (~105 lines)
        │   ├── config.rs                            # DspParams, profiles, AtomicConfig (~115 lines)
        │   ├── dsp/
        │   │   ├── mod.rs                           # DspProcessor + cooldown gate (~95 lines)
        │   │   ├── biquad.rs                        # O(1) Butterworth low-pass filter (~65 lines)
        │   │   └── onset.rs                         # O(1) dual-envelope onset detector (~55 lines)
        │   ├── hidpp/
        │   │   ├── mod.rs                           # Protocol constants, types, errors (~95 lines)
        │   │   └── codec.rs                         # Pure IRoot & 0x19b0 encode/decode (~115 lines)
        │   └── engine.rs                            # SPSC AudioRing + HapticsWorker (~115 lines)
        └── tests/
            ├── config_tests.rs                      # Clamping & AtomicConfig tests
            ├── biquad_tests.rs                      # Frequency attenuation & reset tests
            ├── onset_dsp_tests.rs                   # Onset, steady-tone, cooldown tests
            ├── hidpp_tests.rs                       # Byte-level 0x19b0 capture tests
            └── engine_tests.rs                      # SPSC ring, worker, & timing tests
```

---

### Task 0: Host Toolchain Prerequisite Gate (Windows)

**Files:** None (environment verification/setup only)

- [ ] **Step 1: Verify Rust and MSVC C++ Build Tools availability**

Run in PowerShell:

```powershell
rustc --version; cargo --version; cargo clippy --version
& "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -all -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property displayName
```

Expected if ready: `rustc 1.x`, `cargo 1.x`, `clippy 0.1.x`, and `Visual Studio Community 2026`.

- [ ] **Step 2: Install missing prerequisites (only if Step 1 fails)**

1. Install Rust via `rustup`:

```powershell
winget install --id Rustlang.Rustup -e --source winget
```

2. Open Visual Studio Installer for **Visual Studio Community 2026** and add the **"Desktop development with C++"** workload (ensuring `Microsoft.VisualStudio.Component.VC.Tools.x86.x64` and the latest Windows 10/11 SDK are selected).
3. Open a fresh PowerShell session and ensure `stable-x86_64-pc-windows-msvc` is active:

```powershell
rustup default stable-x86_64-pc-windows-msvc
rustup component add rustfmt clippy
```

- [ ] **Step 3: Re-verify toolchain**

Run:

```powershell
rustc --version; cargo --version; cargo fmt --version; cargo clippy --version
```

Expected: All four commands exit 0 and print version strings.

---

### Task 1: Workspace Bootstrap & Clean Code Guardrails

**Files:**
- Create: `.editorconfig`
- Create: `.gitignore`
- Create: `rustfmt.toml`
- Create: `clippy.toml`
- Create: `Cargo.toml`
- Create: `crates/haptics-core/Cargo.toml`
- Create: `crates/haptics-core/src/lib.rs`

- [ ] **Step 1: Create `.editorconfig`**

```ini
root = true

[*]
charset = utf-8
end_of_line = lf
insert_final_newline = true
trim_trailing_whitespace = true

[*.{rs,toml}]
indent_style = space
indent_size = 4

[*.{ts,tsx,css,json,yml,yaml,md}]
indent_style = space
indent_size = 2

[Makefile]
indent_style = tab
```

- [ ] **Step 2: Create `.gitignore`**

```gitignore
/target
**/*.rs.bk
.DS_Store
Thumbs.db
```

- [ ] **Step 3: Create `rustfmt.toml`**

```toml
edition = "2021"
newline_style = "Unix"
max_width = 100
```

- [ ] **Step 4: Create `clippy.toml`**

```toml
cognitive-complexity-threshold = 10
too-many-lines-threshold = 40
```

- [ ] **Step 5: Create root `Cargo.toml`**

```toml
[workspace]
resolver = "2"
members = ["crates/haptics-core"]

[workspace.package]
version = "0.1.0"
edition = "2021"
license = "MIT"

[workspace.lints.clippy]
all = { level = "warn", priority = -1 }
cognitive_complexity = "warn"
too_many_lines = "warn"
```

- [ ] **Step 6: Create `crates/haptics-core/Cargo.toml` and initial `crates/haptics-core/src/lib.rs`**

`crates/haptics-core/Cargo.toml`:

```toml
[package]
name = "haptics-core"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
ringbuf = "0.4"

[lints]
workspace = true
```

`crates/haptics-core/src/lib.rs`:

```rust
//! Pure domain logic, DSP pipeline, and HID++ 2.0 `0x19b0` codec for MX Master 4 haptics.
```

- [ ] **Step 7: Verify formatting, build, and Clippy guardrails**

Run:

```powershell
cargo fmt --check; cargo check --workspace; cargo clippy --workspace --all-targets -- -D warnings
```

Expected: All three commands exit 0 with zero warnings.

- [ ] **Step 8: Commit**

Never stage `.atl/`.

```powershell
git add .editorconfig .gitignore rustfmt.toml clippy.toml Cargo.toml Cargo.lock crates/haptics-core/Cargo.toml crates/haptics-core/src/lib.rs
git commit -m "chore(workspace): bootstrap Cargo workspace and code quality guardrails"
```

---

### Task 2: Domain Ports & Lock-Free `AtomicConfig` (TDD)

**Files:**
- Create: `crates/haptics-core/tests/config_tests.rs`
- Create: `crates/haptics-core/src/ports.rs`
- Create: `crates/haptics-core/src/config.rs`
- Modify: `crates/haptics-core/src/lib.rs`

- [ ] **Step 1: Write the failing tests in `crates/haptics-core/tests/config_tests.rs`**

```rust
use haptics_core::config::{AtomicConfig, DspParams};

#[test]
fn default_params_match_spec_baseline() {
    let params = DspParams::default();
    assert!(params.enabled);
    assert!((params.lowpass_hz - 120.0).abs() < f32::EPSILON);
    assert!((params.threshold - 0.22).abs() < f32::EPSILON);
    assert!((params.heavy_threshold_multiplier - 1.8).abs() < f32::EPSILON);
    assert_eq!(params.cooldown_ms, 24);
    assert_eq!(params.intensity, 75);
    assert_eq!(params.light_waveform_id, 4);
    assert_eq!(params.heavy_waveform_id, 1);
}

#[test]
fn clamped_bounds_enforce_valid_ranges_and_guard_nan() {
    let extreme_low = DspParams {
        enabled: true,
        lowpass_hz: 5.0,
        threshold: 0.0,
        heavy_threshold_multiplier: 0.5,
        cooldown_ms: 4,
        intensity: 0,
        light_waveform_id: 4,
        heavy_waveform_id: 1,
    }
    .clamped();
    assert_eq!(extreme_low.lowpass_hz, 30.0);
    assert_eq!(extreme_low.threshold, 0.001);
    assert_eq!(extreme_low.heavy_threshold_multiplier, 1.0);
    assert_eq!(extreme_low.cooldown_ms, 16);

    let extreme_high = DspParams {
        enabled: false,
        lowpass_hz: 400.0,
        threshold: 5.0,
        heavy_threshold_multiplier: 25.0,
        cooldown_ms: 999,
        intensity: 200,
        light_waveform_id: 4,
        heavy_waveform_id: 1,
    }
    .clamped();
    assert_eq!(extreme_high.lowpass_hz, 160.0);
    assert_eq!(extreme_high.threshold, 1.0);
    assert_eq!(extreme_high.heavy_threshold_multiplier, 10.0);
    assert_eq!(extreme_high.cooldown_ms, 500);
    assert_eq!(extreme_high.intensity, 100);

    let nan_params = DspParams {
        lowpass_hz: f32::NAN,
        threshold: f32::NAN,
        heavy_threshold_multiplier: f32::NAN,
        ..DspParams::default()
    }
    .clamped();
    assert_eq!(nan_params.lowpass_hz, 120.0);
    assert_eq!(nan_params.threshold, 0.22);
    assert_eq!(nan_params.heavy_threshold_multiplier, 1.8);
}

#[test]
fn atomic_config_flags_hardware_sync_only_for_enabled_or_intensity() {
    let cfg = AtomicConfig::new(DspParams::default());

    let dsp_only = DspParams {
        lowpass_hz: 140.0,
        threshold: 0.18,
        cooldown_ms: 18,
        ..DspParams::default()
    };
    let change = cfg.update(dsp_only);
    assert!(!change.hardware_config_changed);
    assert_eq!(cfg.snapshot().lowpass_hz, 140.0);
    assert_eq!(cfg.snapshot().cooldown_ms, 18);

    let intensity_change = cfg.update(DspParams {
        intensity: 90,
        ..dsp_only
    });
    assert!(intensity_change.hardware_config_changed);
    assert_eq!(cfg.snapshot().intensity, 90);

    let enable_change = cfg.update(DspParams {
        enabled: false,
        intensity: 90,
        ..dsp_only
    });
    assert!(enable_change.hardware_config_changed);
    assert!(!cfg.snapshot().enabled);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --package haptics-core --test config_tests`
Expected: FAIL with unresolved import `haptics_core::config`.

- [ ] **Step 3: Create `crates/haptics-core/src/ports.rs`, `crates/haptics-core/src/config.rs`, and update `crates/haptics-core/src/lib.rs`**

`crates/haptics-core/src/ports.rs`:

```rust
use core::fmt;

use crate::config::ProfileCollection;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImpactLevel {
    Light,
    Heavy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportKind {
    LogiBolt,
    BluetoothLe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    Disconnected,
    Connected(TransportKind),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioTarget {
    SystemOutput,
    Process { executable: String },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HapticEvent {
    pub level: ImpactLevel,
    pub waveform_id: u8,
    pub strength: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HapticError {
    Disconnected,
    PermissionDenied(String),
    DeviceIo(String),
    AudioUnavailable(String),
    Storage(String),
}

impl fmt::Display for HapticError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disconnected => write!(f, "MX Master 4 is disconnected"),
            Self::PermissionDenied(msg) => write!(f, "permission denied: {msg}"),
            Self::DeviceIo(msg) => write!(f, "device I/O error: {msg}"),
            Self::AudioUnavailable(msg) => write!(f, "audio capture unavailable: {msg}"),
            Self::Storage(msg) => write!(f, "profile storage error: {msg}"),
        }
    }
}

impl std::error::Error for HapticError {}

pub trait Clock {
    fn now_ms(&self) -> u64;
}

pub trait HapticSink {
    fn play_waveform(&mut self, waveform_id: u8) -> Result<(), HapticError>;
    fn drain_rx(&mut self);
    fn set_device_config(&mut self, enabled: bool, intensity: u8) -> Result<(), HapticError>;
    fn connection_state(&self) -> ConnectionState;
}

pub trait AudioSource {
    fn start(&mut self, target: &AudioTarget) -> Result<(), HapticError>;
    fn stop(&mut self);
}

pub trait ProfileStore {
    fn load(&self) -> Result<ProfileCollection, HapticError>;
    fn save(&self, profiles: &ProfileCollection) -> Result<(), HapticError>;
}

pub trait ActiveAppDetector {
    fn foreground_executable(&self) -> Option<String>;
}
```

`crates/haptics-core/src/config.rs`:

```rust
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};

use crate::ports::AudioTarget;

pub const MIN_LOWPASS_HZ: f32 = 30.0;
pub const MAX_LOWPASS_HZ: f32 = 160.0;
pub const DEFAULT_LOWPASS_HZ: f32 = 120.0;
pub const MIN_THRESHOLD: f32 = 0.001;
pub const MAX_THRESHOLD: f32 = 1.0;
pub const DEFAULT_THRESHOLD: f32 = 0.22;
pub const MIN_HEAVY_MULTIPLIER: f32 = 1.0;
pub const MAX_HEAVY_MULTIPLIER: f32 = 10.0;
pub const DEFAULT_HEAVY_MULTIPLIER: f32 = 1.8;
pub const MIN_COOLDOWN_MS: u32 = 16;
pub const MAX_COOLDOWN_MS: u32 = 500;
pub const DEFAULT_COOLDOWN_MS: u32 = 24;
pub const DEFAULT_INTENSITY: u8 = 75;
pub const DEFAULT_LIGHT_WAVEFORM_ID: u8 = 4;
pub const DEFAULT_HEAVY_WAVEFORM_ID: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DspParams {
    pub enabled: bool,
    pub lowpass_hz: f32,
    pub threshold: f32,
    pub heavy_threshold_multiplier: f32,
    pub cooldown_ms: u32,
    pub intensity: u8,
    pub light_waveform_id: u8,
    pub heavy_waveform_id: u8,
}

impl Default for DspParams {
    fn default() -> Self {
        Self {
            enabled: true,
            lowpass_hz: DEFAULT_LOWPASS_HZ,
            threshold: DEFAULT_THRESHOLD,
            heavy_threshold_multiplier: DEFAULT_HEAVY_MULTIPLIER,
            cooldown_ms: DEFAULT_COOLDOWN_MS,
            intensity: DEFAULT_INTENSITY,
            light_waveform_id: DEFAULT_LIGHT_WAVEFORM_ID,
            heavy_waveform_id: DEFAULT_HEAVY_WAVEFORM_ID,
        }
    }
}

impl DspParams {
    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            enabled: self.enabled,
            lowpass_hz: clamp_finite(
                self.lowpass_hz,
                MIN_LOWPASS_HZ,
                MAX_LOWPASS_HZ,
                DEFAULT_LOWPASS_HZ,
            ),
            threshold: clamp_finite(
                self.threshold,
                MIN_THRESHOLD,
                MAX_THRESHOLD,
                DEFAULT_THRESHOLD,
            ),
            heavy_threshold_multiplier: clamp_finite(
                self.heavy_threshold_multiplier,
                MIN_HEAVY_MULTIPLIER,
                MAX_HEAVY_MULTIPLIER,
                DEFAULT_HEAVY_MULTIPLIER,
            ),
            cooldown_ms: self.cooldown_ms.clamp(MIN_COOLDOWN_MS, MAX_COOLDOWN_MS),
            intensity: self.intensity.min(100),
            light_waveform_id: self.light_waveform_id,
            heavy_waveform_id: self.heavy_waveform_id,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HapticProfile {
    pub name: String,
    pub match_executables: Vec<String>,
    pub dsp: DspParams,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileMode {
    Auto,
    Manual,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProfileCollection {
    pub active_mode: ProfileMode,
    pub selected_profile: String,
    pub audio_target: AudioTarget,
    pub profiles: Vec<HapticProfile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigChange {
    pub hardware_config_changed: bool,
}

pub struct AtomicConfig {
    enabled: AtomicBool,
    lowpass_bits: AtomicU32,
    threshold_bits: AtomicU32,
    heavy_mult_bits: AtomicU32,
    cooldown_ms: AtomicU32,
    intensity: AtomicU8,
    light_waveform_id: AtomicU8,
    heavy_waveform_id: AtomicU8,
}

impl AtomicConfig {
    #[must_use]
    pub fn new(params: DspParams) -> Self {
        let p = params.clamped();
        Self {
            enabled: AtomicBool::new(p.enabled),
            lowpass_bits: AtomicU32::new(p.lowpass_hz.to_bits()),
            threshold_bits: AtomicU32::new(p.threshold.to_bits()),
            heavy_mult_bits: AtomicU32::new(p.heavy_threshold_multiplier.to_bits()),
            cooldown_ms: AtomicU32::new(p.cooldown_ms),
            intensity: AtomicU8::new(p.intensity),
            light_waveform_id: AtomicU8::new(p.light_waveform_id),
            heavy_waveform_id: AtomicU8::new(p.heavy_waveform_id),
        }
    }

    pub fn update(&self, params: DspParams) -> ConfigChange {
        let p = params.clamped();
        let prev_enabled = self.enabled.swap(p.enabled, Ordering::Relaxed);
        self.lowpass_bits.store(p.lowpass_hz.to_bits(), Ordering::Relaxed);
        self.threshold_bits.store(p.threshold.to_bits(), Ordering::Relaxed);
        self.heavy_mult_bits
            .store(p.heavy_threshold_multiplier.to_bits(), Ordering::Relaxed);
        self.cooldown_ms.store(p.cooldown_ms, Ordering::Relaxed);
        let prev_intensity = self.intensity.swap(p.intensity, Ordering::Relaxed);
        self.light_waveform_id.store(p.light_waveform_id, Ordering::Relaxed);
        self.heavy_waveform_id.store(p.heavy_waveform_id, Ordering::Relaxed);

        ConfigChange {
            hardware_config_changed: prev_enabled != p.enabled || prev_intensity != p.intensity,
        }
    }

    #[must_use]
    pub fn snapshot(&self) -> DspParams {
        DspParams {
            enabled: self.enabled.load(Ordering::Relaxed),
            lowpass_hz: f32::from_bits(self.lowpass_bits.load(Ordering::Relaxed)),
            threshold: f32::from_bits(self.threshold_bits.load(Ordering::Relaxed)),
            heavy_threshold_multiplier: f32::from_bits(
                self.heavy_mult_bits.load(Ordering::Relaxed),
            ),
            cooldown_ms: self.cooldown_ms.load(Ordering::Relaxed),
            intensity: self.intensity.load(Ordering::Relaxed),
            light_waveform_id: self.light_waveform_id.load(Ordering::Relaxed),
            heavy_waveform_id: self.heavy_waveform_id.load(Ordering::Relaxed),
        }
    }
}

fn clamp_finite(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}
```

`crates/haptics-core/src/lib.rs`:

```rust
//! Pure domain logic, DSP pipeline, and HID++ 2.0 `0x19b0` codec for MX Master 4 haptics.

pub mod config;
pub mod ports;
```

- [ ] **Step 4: Run formatting, tests, and Clippy**

Run:

```powershell
cargo fmt --check; cargo test --package haptics-core --test config_tests; cargo clippy --workspace --all-targets -- -D warnings
```

Expected: All tests in `config_tests` PASS; zero Clippy or formatting issues.

- [ ] **Step 5: Commit**

```powershell
git add crates/haptics-core/src/lib.rs crates/haptics-core/src/ports.rs crates/haptics-core/src/config.rs crates/haptics-core/tests/config_tests.rs
git commit -m "feat(core): add hexagonal ports and lock-free AtomicConfig"
```

---

### Task 3: O(1) Biquad Butterworth Low-Pass Filter (TDD)

**Files:**
- Create: `crates/haptics-core/tests/biquad_tests.rs`
- Create: `crates/haptics-core/src/dsp/biquad.rs`
- Create: `crates/haptics-core/src/dsp/mod.rs`
- Modify: `crates/haptics-core/src/lib.rs`

- [ ] **Step 1: Write the failing tests in `crates/haptics-core/tests/biquad_tests.rs`**

```rust
use core::f32::consts::TAU;

use haptics_core::dsp::biquad::BiquadLowPass;

fn sine_rms_after_settle(filter: &mut BiquadLowPass, freq_hz: f32, sample_rate: f32) -> f32 {
    let total = 4800usize;
    let settle = 2400usize;
    let mut sum_sq = 0.0f32;
    for i in 0..total {
        let sample = (TAU * freq_hz * i as f32 / sample_rate).sin();
        let out = filter.process_sample(sample);
        if i >= settle {
            sum_sq += out * out;
        }
    }
    (sum_sq / (total - settle) as f32).sqrt()
}

#[test]
fn passes_low_frequency_and_attenuates_high_frequency() {
    let sample_rate = 48_000.0;
    let mut low_filter = BiquadLowPass::new(sample_rate, 120.0);
    let rms_80 = sine_rms_after_settle(&mut low_filter, 80.0, sample_rate);

    let mut high_filter = BiquadLowPass::new(sample_rate, 120.0);
    let rms_2k = sine_rms_after_settle(&mut high_filter, 2_000.0, sample_rate);

    assert!(rms_80 > 0.5, "expected 80 Hz pass-through RMS > 0.5, got {rms_80}");
    assert!(rms_2k < 0.05, "expected 2 kHz RMS < 0.05, got {rms_2k}");
}

#[test]
fn live_cutoff_update_and_reset_keep_state_clean() {
    let mut filter = BiquadLowPass::new(48_000.0, 120.0);
    assert!(filter.process_sample(1.0).is_finite());
    filter.set_cutoff(60.0);
    assert!(filter.process_sample(0.5).is_finite());
    filter.set_cutoff(160.0);
    filter.reset();
    assert_eq!(filter.process_sample(0.0), 0.0);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --package haptics-core --test biquad_tests`
Expected: FAIL with unresolved import `haptics_core::dsp`.

- [ ] **Step 3: Create `crates/haptics-core/src/dsp/biquad.rs`, `crates/haptics-core/src/dsp/mod.rs`, and export in `crates/haptics-core/src/lib.rs`**

`crates/haptics-core/src/dsp/biquad.rs`:

```rust
use core::f32::consts::{FRAC_1_SQRT_2, TAU};

const CUTOFF_EPSILON_HZ: f32 = 0.01;

/// Second-order Butterworth low-pass filter using Direct Form II Transposed.
/// Runs in O(1) time per sample with zero heap allocations.
#[derive(Debug, Clone, Copy)]
pub struct BiquadLowPass {
    sample_rate: f32,
    cutoff_hz: f32,
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl BiquadLowPass {
    #[must_use]
    pub fn new(sample_rate: f32, cutoff_hz: f32) -> Self {
        let safe_rate = sample_rate.max(1.0);
        let safe_cutoff = clamp_cutoff(safe_rate, cutoff_hz);
        let mut filter = Self {
            sample_rate: safe_rate,
            cutoff_hz: safe_cutoff,
            b0: 0.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        };
        filter.recompute_coefficients(safe_cutoff);
        filter
    }

    pub fn set_cutoff(&mut self, cutoff_hz: f32) {
        let clamped = clamp_cutoff(self.sample_rate, cutoff_hz);
        if (clamped - self.cutoff_hz).abs() < CUTOFF_EPSILON_HZ {
            return;
        }
        self.cutoff_hz = clamped;
        self.recompute_coefficients(clamped);
    }

    pub fn process_sample(&mut self, input: f32) -> f32 {
        let output = self.b0 * input + self.z1;
        self.z1 = self.b1 * input - self.a1 * output + self.z2;
        self.z2 = self.b2 * input - self.a2 * output;
        output
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    fn recompute_coefficients(&mut self, cutoff_hz: f32) {
        let omega = TAU * cutoff_hz / self.sample_rate;
        let (sin_w, cos_w) = omega.sin_cos();
        let alpha = sin_w / (2.0 * FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let b1 = (1.0 - cos_w) / a0;
        let b0 = b1 * 0.5;
        self.b0 = b0;
        self.b1 = b1;
        self.b2 = b0;
        self.a1 = (-2.0 * cos_w) / a0;
        self.a2 = (1.0 - alpha) / a0;
    }
}

fn clamp_cutoff(sample_rate: f32, cutoff_hz: f32) -> f32 {
    cutoff_hz.clamp(1.0, sample_rate * 0.45)
}
```

`crates/haptics-core/src/dsp/mod.rs`:

```rust
pub mod biquad;
```

`crates/haptics-core/src/lib.rs`:

```rust
//! Pure domain logic, DSP pipeline, and HID++ 2.0 `0x19b0` codec for MX Master 4 haptics.

pub mod config;
pub mod dsp;
pub mod ports;
```

- [ ] **Step 4: Run formatting, tests, and Clippy**

Run:

```powershell
cargo fmt --check; cargo test --package haptics-core --test biquad_tests; cargo clippy --workspace --all-targets -- -D warnings
```

Expected: All tests in `biquad_tests` PASS; zero Clippy or formatting issues.

- [ ] **Step 5: Commit**

```powershell
git add crates/haptics-core/src/lib.rs crates/haptics-core/src/dsp/mod.rs crates/haptics-core/src/dsp/biquad.rs crates/haptics-core/tests/biquad_tests.rs
git commit -m "feat(dsp): add O(1) Butterworth biquad low-pass filter"
```

---

### Task 4: Dual-Envelope Onset Detector & `DspProcessor` with Cooldown Gate (TDD)

**Files:**
- Create: `crates/haptics-core/tests/onset_dsp_tests.rs`
- Create: `crates/haptics-core/src/dsp/onset.rs`
- Modify: `crates/haptics-core/src/dsp/mod.rs`

- [ ] **Step 1: Write the failing tests in `crates/haptics-core/tests/onset_dsp_tests.rs`**

```rust
use core::f32::consts::TAU;

use haptics_core::config::DspParams;
use haptics_core::dsp::DspProcessor;
use haptics_core::ports::{HapticEvent, ImpactLevel};

const SAMPLE_RATE: f32 = 48_000.0;
const BLOCK_SIZE: usize = 256;

fn make_sine_block(start_sample: usize, amp: f32, active_end_sample: usize) -> [f32; BLOCK_SIZE] {
    let mut block = [0.0f32; BLOCK_SIZE];
    for (i, slot) in block.iter_mut().enumerate() {
        let idx = start_sample + i;
        if idx < active_end_sample {
            *slot = amp * (TAU * 80.0 * idx as f32 / SAMPLE_RATE).sin();
        }
    }
    block
}

fn collect_events(
    proc: &mut DspProcessor,
    params: &DspParams,
    total_blocks: usize,
    mut sample_fn: impl FnMut(usize) -> f32,
) -> Vec<(u64, HapticEvent)> {
    let mut events = Vec::new();
    let mut block = [0.0f32; BLOCK_SIZE];
    for b in 0..total_blocks {
        let base = b * BLOCK_SIZE;
        for (i, slot) in block.iter_mut().enumerate() {
            *slot = sample_fn(base + i);
        }
        let now_ms = (base as u64 * 1000) / SAMPLE_RATE as u64;
        if let Some(ev) = proc.process_block(&block, params, now_ms) {
            events.push((now_ms, ev));
        }
    }
    events
}

#[test]
fn silence_emits_no_events() {
    let mut proc = DspProcessor::new(SAMPLE_RATE);
    let params = DspParams::default();
    let events = collect_events(&mut proc, &params, 40, |_| 0.0);
    assert!(events.is_empty());
}

#[test]
fn moderate_burst_triggers_light_and_strong_burst_triggers_heavy() {
    let params = DspParams::default();

    let mut light_proc = DspProcessor::new(SAMPLE_RATE);
    let light_events = collect_events(&mut light_proc, &params, 8, |idx| {
        if idx < 720 {
            0.45 * (TAU * 80.0 * idx as f32 / SAMPLE_RATE).sin()
        } else {
            0.0
        }
    });
    assert_eq!(light_events.len(), 1);
    assert_eq!(light_events[0].1.level, ImpactLevel::Light);
    assert_eq!(light_events[0].1.waveform_id, params.light_waveform_id);

    let mut heavy_proc = DspProcessor::new(SAMPLE_RATE);
    let heavy_events = collect_events(&mut heavy_proc, &params, 8, |idx| {
        if idx < 720 {
            (TAU * 80.0 * idx as f32 / SAMPLE_RATE).sin()
        } else {
            0.0
        }
    });
    assert_eq!(heavy_events.len(), 1);
    assert_eq!(heavy_events[0].1.level, ImpactLevel::Heavy);
    assert_eq!(heavy_events[0].1.waveform_id, params.heavy_waveform_id);
}

#[test]
fn steady_bass_tone_does_not_retrigger_after_warmup() {
    let mut proc = DspProcessor::new(SAMPLE_RATE);
    let params = DspParams::default();
    let events = collect_events(&mut proc, &params, 132, |idx| {
        0.60 * (TAU * 80.0 * idx as f32 / SAMPLE_RATE).sin()
    });
    let after_warmup = events.into_iter().filter(|(t, _)| *t >= 200).count();
    assert_eq!(after_warmup, 0);
}

#[test]
fn cooldown_suppresses_rapid_burst_and_allows_later_burst() {
    let mut proc = DspProcessor::new(SAMPLE_RATE);
    let params = DspParams {
        cooldown_ms: 24,
        ..DspParams::default()
    };
    let in_burst = |idx: usize, start_ms: usize, end_ms: usize| -> bool {
        let ms = idx * 1000 / SAMPLE_RATE as usize;
        ms >= start_ms && ms < end_ms
    };
    let events = collect_events(&mut proc, &params, 25, |idx| {
        if in_burst(idx, 50, 58) || in_burst(idx, 62, 68) || in_burst(idx, 90, 98) {
            0.85 * (TAU * 80.0 * idx as f32 / SAMPLE_RATE).sin()
        } else {
            0.0
        }
    });
    assert_eq!(events.len(), 2, "expected first and third bursts only, got {events:?}");
    assert!(events[1].0 >= events[0].0 + 24);
}

#[test]
fn disabled_params_suppress_output() {
    let mut proc = DspProcessor::new(SAMPLE_RATE);
    let params = DspParams {
        enabled: false,
        ..DspParams::default()
    };
    let block = make_sine_block(0, 1.0, BLOCK_SIZE);
    assert!(proc.process_block(&block, &params, 10).is_none());
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --package haptics-core --test onset_dsp_tests`
Expected: FAIL with missing `DspProcessor`.

- [ ] **Step 3: Create `crates/haptics-core/src/dsp/onset.rs` and update `crates/haptics-core/src/dsp/mod.rs`**

`crates/haptics-core/src/dsp/onset.rs`:

```rust
const FAST_TAU_SECS: f32 = 0.002;
const SLOW_TAU_SECS: f32 = 0.040;

/// Dual-envelope transient detector comparing a fast (~2 ms) and slow (~40 ms) follower.
/// Runs in O(1) time per sample with zero heap allocations.
#[derive(Debug, Clone, Copy)]
pub struct OnsetDetector {
    fast_alpha: f32,
    slow_alpha: f32,
    fast_env: f32,
    slow_env: f32,
}

impl OnsetDetector {
    #[must_use]
    pub fn new(sample_rate: f32) -> Self {
        let safe_rate = sample_rate.max(1.0);
        Self {
            fast_alpha: coeff(safe_rate, FAST_TAU_SECS),
            slow_alpha: coeff(safe_rate, SLOW_TAU_SECS),
            fast_env: 0.0,
            slow_env: 0.0,
        }
    }

    pub fn process_sample(&mut self, sample: f32) -> f32 {
        let rect = sample.abs();
        self.fast_env += self.fast_alpha * (rect - self.fast_env);
        self.slow_env += self.slow_alpha * (rect - self.slow_env);
        (self.fast_env - self.slow_env).max(0.0)
    }

    pub fn reset(&mut self) {
        self.fast_env = 0.0;
        self.slow_env = 0.0;
    }
}

fn coeff(sample_rate: f32, tau_secs: f32) -> f32 {
    1.0 - (-1.0 / (sample_rate * tau_secs)).exp()
}
```

`crates/haptics-core/src/dsp/mod.rs`:

```rust
pub mod biquad;
pub mod onset;

use crate::config::DspParams;
use crate::dsp::biquad::BiquadLowPass;
use crate::dsp::onset::OnsetDetector;
use crate::ports::{HapticEvent, ImpactLevel};

/// O(1)-per-sample audio-to-haptic processor with low-pass filtering, onset detection,
/// impact classification, and cooldown gating.
#[derive(Debug, Clone, Copy)]
pub struct DspProcessor {
    lowpass: BiquadLowPass,
    onset: OnsetDetector,
    last_trigger_ms: Option<u64>,
}

impl DspProcessor {
    #[must_use]
    pub fn new(sample_rate: f32) -> Self {
        Self {
            lowpass: BiquadLowPass::new(sample_rate, 120.0),
            onset: OnsetDetector::new(sample_rate),
            last_trigger_ms: None,
        }
    }

    pub fn process_block(
        &mut self,
        samples: &[f32],
        params: &DspParams,
        now_ms: u64,
    ) -> Option<HapticEvent> {
        self.lowpass.set_cutoff(params.lowpass_hz);
        let peak_onset = self.update_peak_onset(samples);

        if !params.enabled || peak_onset < params.threshold || self.in_cooldown(now_ms, params) {
            return None;
        }

        self.last_trigger_ms = Some(now_ms);
        Some(classify_event(peak_onset, params))
    }

    pub fn reset(&mut self) {
        self.lowpass.reset();
        self.onset.reset();
        self.last_trigger_ms = None;
    }

    fn update_peak_onset(&mut self, samples: &[f32]) -> f32 {
        let mut peak = 0.0f32;
        for &sample in samples {
            let filtered = self.lowpass.process_sample(sample);
            let value = self.onset.process_sample(filtered);
            if value > peak {
                peak = value;
            }
        }
        peak
    }

    fn in_cooldown(&self, now_ms: u64, params: &DspParams) -> bool {
        let Some(last) = self.last_trigger_ms else {
            return false;
        };
        now_ms.saturating_sub(last) < u64::from(params.cooldown_ms)
    }
}

fn classify_event(peak_onset: f32, params: &DspParams) -> HapticEvent {
    let heavy_threshold = params.threshold * params.heavy_threshold_multiplier;
    let (level, waveform_id) = if peak_onset >= heavy_threshold {
        (ImpactLevel::Heavy, params.heavy_waveform_id)
    } else {
        (ImpactLevel::Light, params.light_waveform_id)
    };
    HapticEvent {
        level,
        waveform_id,
        strength: peak_onset,
    }
}
```

- [ ] **Step 4: Run formatting, tests, and Clippy**

Run:

```powershell
cargo fmt --check; cargo test --package haptics-core --test onset_dsp_tests; cargo clippy --workspace --all-targets -- -D warnings
```

Expected: All tests in `onset_dsp_tests` PASS; zero Clippy or formatting issues.

- [ ] **Step 5: Commit**

```powershell
git add crates/haptics-core/src/dsp/mod.rs crates/haptics-core/src/dsp/onset.rs crates/haptics-core/tests/onset_dsp_tests.rs
git commit -m "feat(dsp): add dual-envelope onset detector and cooldown processor"
```

---

### Task 5: Pure HID++ 2.0 `IRoot` & `0x19b0` Wire Codec (TDD)

**Files:**
- Create: `crates/haptics-core/tests/hidpp_tests.rs`
- Create: `crates/haptics-core/src/hidpp/mod.rs`
- Create: `crates/haptics-core/src/hidpp/codec.rs`
- Modify: `crates/haptics-core/src/lib.rs`

- [ ] **Step 1: Write the failing tests in `crates/haptics-core/tests/hidpp_tests.rs`**

```rust
use haptics_core::hidpp::codec::{
    decode_capabilities, decode_configuration, decode_get_feature, decode_haptic_status,
    encode_get_capabilities, encode_get_configuration, encode_get_feature,
    encode_get_haptic_status, encode_play_waveform, encode_set_configuration,
};
use haptics_core::hidpp::{
    HapticConfig, HidppError, FEATURE_HAPTIC_FEEDBACK, LONG_REPORT_LEN,
};

#[test]
fn iroot_get_feature_encodes_and_decodes_slot_and_errors() {
    let req = encode_get_feature(0xff, FEATURE_HAPTIC_FEEDBACK, 0x0f);
    assert_eq!(req[0], 0x11);
    assert_eq!(req[1], 0xff);
    assert_eq!(req[2], 0x00);
    assert_eq!(req[3], 0x0f);
    assert_eq!(&req[4..6], &[0x19, 0xb0]);

    let mut resp = [0u8; LONG_REPORT_LEN];
    resp[0..5].copy_from_slice(&[0x11, 0xff, 0x00, 0x0f, 0x0b]);
    assert_eq!(decode_get_feature(&resp, FEATURE_HAPTIC_FEEDBACK), Ok(0x0b));

    resp[4] = 0x00;
    assert_eq!(
        decode_get_feature(&resp, FEATURE_HAPTIC_FEEDBACK),
        Err(HidppError::FeatureUnsupported(FEATURE_HAPTIC_FEEDBACK))
    );

    let mut err_resp = [0u8; LONG_REPORT_LEN];
    err_resp[0..6].copy_from_slice(&[0x11, 0xff, 0xff, 0x00, 0x0f, 0x02]);
    assert_eq!(
        decode_get_feature(&err_resp, FEATURE_HAPTIC_FEEDBACK),
        Err(HidppError::DeviceError(0x02))
    );
}

#[test]
fn capabilities_decode_matches_real_mx4_capture() {
    let req = encode_get_capabilities(0xff, 0x0b, 0x0f);
    assert_eq!(&req[0..4], &[0x11, 0xff, 0x0b, 0x0f]);

    let capture: [u8; LONG_REPORT_LEN] = [
        0x11, 0xff, 0x0b, 0x0f, 0x00, 0x01, 0x00, 0x3c, 0x08, 0x00, 0x7f, 0xff, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00,
    ];
    let caps = decode_capabilities(&capture).expect("valid capabilities capture");
    assert_eq!(caps.waveform_bitmask, 0x7fff);
    let ids = caps.supported_waveforms();
    assert_eq!(ids.len(), 15);
    assert!(ids.contains(&0x01));
    assert!(ids.contains(&0x04));
    assert!(!ids.contains(&0x0f));
}

#[test]
fn configuration_preserves_unknown_flags_and_encodes_set_payload() {
    let get_req = encode_get_configuration(0xff, 0x0b, 0x0f);
    assert_eq!(&get_req[0..4], &[0x11, 0xff, 0x0b, 0x1f]);

    let mut resp = [0u8; LONG_REPORT_LEN];
    resp[0..6].copy_from_slice(&[0x11, 0xff, 0x0b, 0x1f, 0x82, 0x02]);
    let cfg = decode_configuration(&resp).expect("valid config response");
    assert_eq!(cfg, HapticConfig { flags: 0x82, intensity: 0x02 });

    let updated = cfg.with_enabled_and_intensity(true, 50);
    assert_eq!(updated.flags, 0x83);
    assert_eq!(updated.intensity, 50);

    let set_req = encode_set_configuration(
        0xff,
        0x0b,
        0x0f,
        HapticConfig {
            flags: 0x01,
            intensity: 0x32,
        },
    );
    assert_eq!(&set_req[0..6], &[0x11, 0xff, 0x0b, 0x2f, 0x01, 0x32]);
}

#[test]
fn status_and_play_waveform_match_wire_contract() {
    let status_req = encode_get_haptic_status(0xff, 0x0b, 0x0f);
    assert_eq!(&status_req[0..4], &[0x11, 0xff, 0x0b, 0x3f]);

    let mut status_resp = [0u8; LONG_REPORT_LEN];
    status_resp[0..5].copy_from_slice(&[0x11, 0xff, 0x0b, 0x3f, 0x00]);
    assert!(decode_haptic_status(&status_resp).expect("ready status").ready);

    status_resp[4] = 0x01;
    assert!(!decode_haptic_status(&status_resp).expect("busy status").ready);

    let play_heavy = encode_play_waveform(0xff, 0x0b, 0x0f, 0x01);
    assert_eq!(&play_heavy[0..6], &[0x11, 0xff, 0x0b, 0x4f, 0x01, 0x00]);

    let play_light = encode_play_waveform(0xff, 0x0b, 0x0f, 0x04);
    assert_eq!(&play_light[0..6], &[0x11, 0xff, 0x0b, 0x4f, 0x04, 0x00]);
}

#[test]
fn invalid_report_length_or_id_returns_error() {
    let short = [0x11, 0xff, 0x0b, 0x0f];
    assert_eq!(decode_capabilities(&short), Err(HidppError::InvalidLength(4)));

    let mut wrong_id = [0u8; LONG_REPORT_LEN];
    wrong_id[0] = 0x10;
    assert_eq!(decode_haptic_status(&wrong_id), Err(HidppError::InvalidReportId(0x10)));
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --package haptics-core --test hidpp_tests`
Expected: FAIL with unresolved import `haptics_core::hidpp`.

- [ ] **Step 3: Create `crates/haptics-core/src/hidpp/mod.rs`, `crates/haptics-core/src/hidpp/codec.rs`, and export in `crates/haptics-core/src/lib.rs`**

`crates/haptics-core/src/hidpp/mod.rs`:

```rust
pub mod codec;

use core::fmt;

pub const REPORT_ID_LONG: u8 = 0x11;
pub const LONG_REPORT_LEN: usize = 20;
pub const ERROR_FEATURE_SLOT: u8 = 0xff;
pub const DEFAULT_SW_ID: u8 = 0x0f;

pub const FEATURE_IROOT: u16 = 0x0000;
pub const FEATURE_HAPTIC_FEEDBACK: u16 = 0x19b0;

pub const FN_GET_CAPABILITIES: u8 = 0x00;
pub const FN_GET_CONFIGURATION: u8 = 0x01;
pub const FN_SET_CONFIGURATION: u8 = 0x02;
pub const FN_GET_HAPTIC_STATUS: u8 = 0x03;
pub const FN_PLAY_WAVEFORM: u8 = 0x04;

pub const FLAG_ENABLED: u8 = 0x01;

pub const WAVEFORM_DAMP_STATE_CHANGE: u8 = 0x01;
pub const WAVEFORM_SUBTLE_COLLISION: u8 = 0x04;

pub type LongReport = [u8; LONG_REPORT_LEN];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HapticCapabilities {
    pub waveform_bitmask: u16,
}

impl HapticCapabilities {
    #[must_use]
    pub fn supported_waveforms(self) -> Vec<u8> {
        let mut ids = Vec::new();
        for bit in 0u8..16 {
            if (self.waveform_bitmask & (1u16 << bit)) != 0 {
                ids.push(bit);
            }
        }
        ids
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HapticConfig {
    pub flags: u8,
    pub intensity: u8,
}

impl HapticConfig {
    #[must_use]
    pub fn with_enabled_and_intensity(self, enabled: bool, intensity: u8) -> Self {
        let flags = if enabled {
            self.flags | FLAG_ENABLED
        } else {
            self.flags & !FLAG_ENABLED
        };
        Self {
            flags,
            intensity: intensity.min(100),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HapticStatus {
    pub ready: bool,
    pub raw_status: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HidppError {
    InvalidLength(usize),
    InvalidReportId(u8),
    FeatureUnsupported(u16),
    DeviceError(u8),
}

impl fmt::Display for HidppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLength(len) => write!(f, "invalid HID++ report length: {len}"),
            Self::InvalidReportId(id) => write!(f, "unexpected HID++ report ID: 0x{id:02x}"),
            Self::FeatureUnsupported(feat) => write!(f, "HID++ feature 0x{feat:04x} unsupported"),
            Self::DeviceError(code) => write!(f, "HID++ device error code: 0x{code:02x}"),
        }
    }
}

impl std::error::Error for HidppError {}
```

`crates/haptics-core/src/hidpp/codec.rs`:

```rust
use crate::hidpp::{
    HapticCapabilities, HapticConfig, HapticStatus, HidppError, LongReport, ERROR_FEATURE_SLOT,
    FN_GET_CAPABILITIES, FN_GET_CONFIGURATION, FN_GET_HAPTIC_STATUS, FN_PLAY_WAVEFORM,
    FN_SET_CONFIGURATION, LONG_REPORT_LEN, REPORT_ID_LONG,
};

#[must_use]
pub fn encode_get_feature(device_index: u8, feature_id: u16, sw_id: u8) -> LongReport {
    let mut buf = header(device_index, 0x00, 0x00, sw_id);
    let [hi, lo] = feature_id.to_be_bytes();
    buf[4] = hi;
    buf[5] = lo;
    buf
}

#[must_use]
pub fn encode_get_capabilities(device_index: u8, feature_index: u8, sw_id: u8) -> LongReport {
    header(device_index, feature_index, FN_GET_CAPABILITIES, sw_id)
}

#[must_use]
pub fn encode_get_configuration(device_index: u8, feature_index: u8, sw_id: u8) -> LongReport {
    header(device_index, feature_index, FN_GET_CONFIGURATION, sw_id)
}

#[must_use]
pub fn encode_set_configuration(
    device_index: u8,
    feature_index: u8,
    sw_id: u8,
    config: HapticConfig,
) -> LongReport {
    let mut buf = header(device_index, feature_index, FN_SET_CONFIGURATION, sw_id);
    buf[4] = config.flags;
    buf[5] = config.intensity;
    buf
}

#[must_use]
pub fn encode_get_haptic_status(device_index: u8, feature_index: u8, sw_id: u8) -> LongReport {
    header(device_index, feature_index, FN_GET_HAPTIC_STATUS, sw_id)
}

/// O(1) hot-path pulse encoder producing a 20-byte HID++ 2.0 long report on the stack.
#[must_use]
pub fn encode_play_waveform(
    device_index: u8,
    feature_index: u8,
    sw_id: u8,
    waveform_id: u8,
) -> LongReport {
    let mut buf = header(device_index, feature_index, FN_PLAY_WAVEFORM, sw_id);
    buf[4] = waveform_id;
    buf
}

pub fn decode_get_feature(report: &[u8], feature_id: u16) -> Result<u8, HidppError> {
    validate_response(report)?;
    let slot = report[4];
    if slot == 0x00 {
        return Err(HidppError::FeatureUnsupported(feature_id));
    }
    Ok(slot)
}

pub fn decode_capabilities(report: &[u8]) -> Result<HapticCapabilities, HidppError> {
    validate_response(report)?;
    let waveform_bitmask = u16::from_be_bytes([report[10], report[11]]);
    Ok(HapticCapabilities { waveform_bitmask })
}

pub fn decode_configuration(report: &[u8]) -> Result<HapticConfig, HidppError> {
    validate_response(report)?;
    Ok(HapticConfig {
        flags: report[4],
        intensity: report[5],
    })
}

pub fn decode_haptic_status(report: &[u8]) -> Result<HapticStatus, HidppError> {
    validate_response(report)?;
    let raw_status = report[4];
    Ok(HapticStatus {
        ready: raw_status == 0x00,
        raw_status,
    })
}

fn header(device_index: u8, feature_index: u8, function_id: u8, sw_id: u8) -> LongReport {
    let mut buf = [0u8; LONG_REPORT_LEN];
    buf[0] = REPORT_ID_LONG;
    buf[1] = device_index;
    buf[2] = feature_index;
    buf[3] = (function_id << 4) | (sw_id & 0x0f);
    buf
}

fn validate_response(report: &[u8]) -> Result<(), HidppError> {
    if report.len() < LONG_REPORT_LEN {
        return Err(HidppError::InvalidLength(report.len()));
    }
    if report[0] != REPORT_ID_LONG {
        return Err(HidppError::InvalidReportId(report[0]));
    }
    if report[2] == ERROR_FEATURE_SLOT {
        return Err(HidppError::DeviceError(report[5]));
    }
    Ok(())
}
```

`crates/haptics-core/src/lib.rs`:

```rust
//! Pure domain logic, DSP pipeline, and HID++ 2.0 `0x19b0` codec for MX Master 4 haptics.

pub mod config;
pub mod dsp;
pub mod hidpp;
pub mod ports;
```

- [ ] **Step 4: Run formatting, tests, and Clippy**

Run:

```powershell
cargo fmt --check; cargo test --package haptics-core --test hidpp_tests; cargo clippy --workspace --all-targets -- -D warnings
```

Expected: All tests in `hidpp_tests` PASS; zero Clippy or formatting issues.

- [ ] **Step 5: Commit**

```powershell
git add crates/haptics-core/src/lib.rs crates/haptics-core/src/hidpp/mod.rs crates/haptics-core/src/hidpp/codec.rs crates/haptics-core/tests/hidpp_tests.rs
git commit -m "feat(hidpp): add pure HID++ 2.0 IRoot and 0x19b0 codec"
```

---

### Task 6: Lock-Free SPSC `AudioRing` & `HapticsWorker` Engine (TDD)

**Files:**
- Create: `crates/haptics-core/tests/engine_tests.rs`
- Create: `crates/haptics-core/src/engine.rs`
- Modify: `crates/haptics-core/src/lib.rs`

- [ ] **Step 1: Write the failing tests in `crates/haptics-core/tests/engine_tests.rs`**

```rust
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
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --package haptics-core --test engine_tests`
Expected: FAIL with unresolved import `haptics_core::engine`.

- [ ] **Step 3: Create `crates/haptics-core/src/engine.rs` and export in `crates/haptics-core/src/lib.rs`**

`crates/haptics-core/src/engine.rs`:

```rust
use std::sync::Arc;

use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};

use crate::config::AtomicConfig;
use crate::dsp::DspProcessor;
use crate::ports::{Clock, HapticEvent, HapticSink};

pub const BLOCK_SIZE: usize = 256;

/// Lock-free producer handle used exclusively by the OS real-time audio callback.
pub struct AudioProducer {
    inner: HeapProd<f32>,
}

impl AudioProducer {
    /// Mixes interleaved multi-channel samples to mono and pushes without allocating or locking.
    /// Returns the number of mono samples dropped due to ring overflow.
    pub fn push_interleaved(&mut self, samples: &[f32], channels: usize) -> usize {
        if channels == 0 {
            return 0;
        }
        let inv = 1.0 / channels as f32;
        let mut dropped = 0usize;
        for frame in samples.chunks_exact(channels) {
            let sum: f32 = frame.iter().copied().sum();
            if self.inner.try_push(sum * inv).is_err() {
                dropped += 1;
            }
        }
        dropped
    }

    /// Pushes pre-mixed mono samples without allocating or locking.
    pub fn push_mono(&mut self, samples: &[f32]) -> usize {
        let mut dropped = 0usize;
        for &sample in samples {
            if self.inner.try_push(sample).is_err() {
                dropped += 1;
            }
        }
        dropped
    }
}

/// Lock-free consumer handle owned by the DSP worker thread.
pub struct AudioConsumer {
    inner: HeapCons<f32>,
}

impl AudioConsumer {
    #[must_use]
    pub fn available(&self) -> usize {
        self.inner.occupied_len()
    }

    pub fn pop_block(&mut self, dst: &mut [f32]) -> usize {
        self.inner.pop_slice(dst)
    }
}

#[must_use]
pub fn audio_ring(capacity_samples: usize) -> (AudioProducer, AudioConsumer) {
    let rb = HeapRb::<f32>::new(capacity_samples.max(BLOCK_SIZE));
    let (prod, cons) = rb.split();
    (AudioProducer { inner: prod }, AudioConsumer { inner: cons })
}

/// Single-threaded DSP + HID++ dispatcher operating on fixed stack blocks.
pub struct HapticsWorker<S: HapticSink, C: Clock> {
    consumer: AudioConsumer,
    sink: S,
    config: Arc<AtomicConfig>,
    clock: C,
    dsp: DspProcessor,
    scratch: [f32; BLOCK_SIZE],
    blocks_seen: u64,
    rx_drain_cadence: u64,
}

impl<S: HapticSink, C: Clock> HapticsWorker<S, C> {
    #[must_use]
    pub fn new(
        consumer: AudioConsumer,
        sink: S,
        config: Arc<AtomicConfig>,
        clock: C,
        sample_rate: f32,
        rx_drain_cadence: u64,
    ) -> Self {
        Self {
            consumer,
            sink,
            config,
            clock,
            dsp: DspProcessor::new(sample_rate),
            scratch: [0.0; BLOCK_SIZE],
            blocks_seen: 0,
            rx_drain_cadence: rx_drain_cadence.max(1),
        }
    }

    pub fn poll_once(&mut self) -> Option<HapticEvent> {
        if self.consumer.available() < BLOCK_SIZE {
            return None;
        }
        let read = self.consumer.pop_block(&mut self.scratch);
        let params = self.config.snapshot();
        let now_ms = self.clock.now_ms();
        let event = self.dsp.process_block(&self.scratch[..read], &params, now_ms);

        self.blocks_seen += 1;
        if let Some(ev) = event {
            let _ = self.sink.play_waveform(ev.waveform_id);
        }
        if self.blocks_seen % self.rx_drain_cadence == 0 {
            self.sink.drain_rx();
        }
        event
    }

    #[must_use]
    pub fn sink(&self) -> &S {
        &self.sink
    }

    #[must_use]
    pub fn clock(&self) -> &C {
        &self.clock
    }
}
```

`crates/haptics-core/src/lib.rs`:

```rust
//! Pure domain logic, DSP pipeline, and HID++ 2.0 `0x19b0` codec for MX Master 4 haptics.

pub mod config;
pub mod dsp;
pub mod engine;
pub mod hidpp;
pub mod ports;
```

- [ ] **Step 4: Run full Phase 1 verification**

Run:

```powershell
cargo fmt --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace
```

Expected: Zero formatting diffs, zero Clippy warnings (all functions pass `cognitive-complexity-threshold = 10` and `too-many-lines-threshold = 40`), and all integration test suites (`config_tests`, `biquad_tests`, `onset_dsp_tests`, `hidpp_tests`, `engine_tests`) PASS.

- [ ] **Step 5: Commit**

```powershell
git add crates/haptics-core/src/lib.rs crates/haptics-core/src/engine.rs crates/haptics-core/tests/engine_tests.rs
git commit -m "feat(core): add lock-free SPSC audio ring and haptics worker"
```

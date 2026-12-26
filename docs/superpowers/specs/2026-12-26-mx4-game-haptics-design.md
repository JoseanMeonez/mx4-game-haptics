# Logitech MX Master 4 Audio-to-Haptics — Design Specification

- **Date:** 2026-12-26
- **Branch:** `feat-mx-master4-game`
- **Status:** Draft — Ready for Review

## 1. Context, Goals, and Non-Goals

### 1.1 Goal
Build a cross-platform desktop application (Windows primary, with Linux and macOS support) that translates live game audio into ultra-low-latency tactile pulses on the **Logitech MX Master 4** mouse by driving its hardware haptic engine directly over **HID++ 2.0 feature `0x19b0` (`hapticFeedback`)**.

### 1.2 Why Not Rattle or Logi Options+ SDK
- **Rattle** (`anthropics/rattle`) is an unmaintained, Linux x86-64 AVX2-only experimental research preview without Windows, macOS, or pre-built binary support. Moreover, CPU memory-check elimination saves nanoseconds, whereas haptic latency on the MX Master 4 is dominated by **millisecond-scale transport and protocol overhead**.
- **Logi Options+ / Logi Actions SDK** introduces ~50–70+ ms of middleware/IPC overhead and depends on proprietary desktop software unavailable on Linux. Speaking HID++ 2.0 directly over Raw HID removes that entire layer.

### 1.3 Hardware & Latency Baseline
- **Polling Rate Ceiling:** The MX Master 4 reports at a hard-capped **125 Hz (8 ms interval)** over both Logi Bolt (2.4 GHz) and Bluetooth LE.
- **Actuator Model:** The mouse plays **discrete firmware waveforms** selected by ID through feature `0x19b0`, not a continuous analog ERM/LRA motor stream.
- **End-to-End Latency Target:** **~8–19 ms** from rendered game audio frame to wireless link dispatch (detailed budget in Section 3.3).

### 1.4 Non-Goals for v1
- No runtime dependency on Logi Options+ or the Logi Actions SDK.
- No gamepad rumble interception (XInput / DualSense virtual controller) in v1.
- No game-specific telemetry plugins (e.g., CS2 GSI or racing simulator UDP bridges) in v1.
- No live audio spectrum visualizer or custom waveform curve editor in v1.

---

## 2. Hexagonal Architecture & Workspace Layout

The project is structured as a **Cargo workspace** paired with a **Tauri v2** desktop shell. All business logic, DSP math, and HID++ frame encoding live in `haptics-core` with zero OS or UI dependencies.

```text
my-game-haptics/
├── .editorconfig
├── rustfmt.toml
├── clippy.toml
├── Cargo.toml
├── crates/
│   ├── haptics-core/          # Pure domain (0 OS/UI dependencies)
│   │   └── src/
│   │       ├── ports.rs       # Traits: AudioSource, HapticSink, ProfileStore, ActiveAppDetector, Clock
│   │       ├── config.rs      # HapticProfile, DspParams, WaveformMapping, AtomicConfig (lock-free)
│   │       ├── dsp.rs         # Biquad low-pass, dual-envelope onset detector, classifier, cooldown
│   │       ├── hidpp.rs       # Pure HID++ 2.0 IRoot (0x0000) & 0x19b0 encoder/decoder
│   │       └── engine.rs      # Lock-free SPSC ring buffer worker orchestration
│   ├── haptics-hal/           # OS adapters + deterministic test doubles
│   │   └── src/
│   │       ├── hid/           # HidppMx4Sink via hidapi (Win Raw HID / Linux hidraw / macOS IOHID)
│   │       ├── audio/         # WASAPI loopback (Win), PipeWire (Linux), CoreAudio Process Tap (macOS)
│   │       ├── profiles/      # TOML persistence + ~1 Hz foreground app detector
│   │       └── mock/          # MockHapticSink + SyntheticAudioSource
│   └── haptics-cli/           # Minimal hardware & benchmark diagnostic binary (probe, play, bench)
└── apps/
    └── desktop/               # Tauri v2 tray-first shell + lightweight Vite/TypeScript control UI
```

### 2.1 Crate Responsibilities & Boundaries

| Crate / App | Responsibility | Allowed Dependencies |
| :--- | :--- | :--- |
| `haptics-core` | Domain types, ports, lock-free `AtomicConfig`, DSP pipeline, HID++ 2.0 wire encoding/decoding, SPSC worker loop. | Pure Rust crates only (e.g., `ringbuf`, standard library atomics). Zero OS, HID, audio, filesystem, or UI crates. |
| `haptics-hal` | Implements core ports using native OS APIs and provides `mock` doubles for hardware-free testing. | `haptics-core`, `hidapi`, platform audio APIs (`wasapi`/`windows`, `pipewire`, `objc2-core-audio`), `serde`/`toml`, `directories`. |
| `haptics-cli` | Headless diagnostic tool: `probe` (queries `IRoot` and `0x19b0` capabilities), `play <id>` (auditions one waveform), `bench` (measures DSP + encoding timing with `MockHapticSink`). | `haptics-core`, `haptics-hal`. |
| `apps/desktop` | Owns the Rust engine lifecycle and native System Tray. Creates the Tauri WebView window strictly on demand and destroys it on close so background RAM/CPU stays minimal while gaming. | `haptics-core`, `haptics-hal`, Tauri v2, Vite/TypeScript frontend. |

---

## 3. Real-Time Data Flow & Concurrency Invariants

```text
[Thread 1: OS RT Audio Callback]
        │  mix stereo→mono (f32), non-blocking push
        ▼
[Preallocated SPSC RingBuffer (lock-free, f32 mono)]
        │  pop 128–256 sample blocks (~2.6–5.3 ms @ 48 kHz)
        ▼
[Thread 2: High-Priority DSP + HID++ Worker] ──► [HidppMx4Sink (0x11 fn=4)] ──► [MX Master 4 (125 Hz)]
        ▲
        │  lock-free Relaxed atomic snapshot
[AtomicConfig] ◄── [Control Plane: Tauri IPC / ~1 Hz ActiveAppDetector / Backoff Supervisor]
```

### 3.1 Thread Isolation & Invariants
1. **Thread 1 — OS Real-Time Audio Callback (`AudioSource`):**
   - Converts incoming frames to mono `f32` and pushes samples into the preallocated SPSC ring buffer.
   - **Strict invariants:** Zero heap allocations, zero mutexes/locks, zero HID, file, logging, or IPC I/O.
   - **Overflow policy:** Drop/overwrite oldest or newest samples silently rather than blocking the OS audio thread.
   - **Platform capture backends:**
     - **Windows (primary):** WASAPI event-driven loopback, including **per-process loopback** (Windows 10 2004+ / Windows 11) so voice chat or music can be excluded.
     - **Linux:** PipeWire monitor stream (`PW_DIRECTION_INPUT`).
     - **macOS (14.2+):** CoreAudio Process Tap (`AudioHardwareCreateProcessTap` + private aggregate device + IOProc callback).
2. **Thread 2 — High-Priority DSP + HID++ Worker (`haptics-core::engine`):**
   - Consumes blocks of **128–256 samples** (~2.6–5.3 ms at 48 kHz).
   - Reads an atomic snapshot from `AtomicConfig` once per block (zero locking).
   - Executes the three-stage DSP pipeline:
     1. **Biquad Butterworth low-pass filter** with configurable cutoff (**30–160 Hz**) to isolate explosions, gunshots, and heavy impacts while attenuating speech/music highs.
     2. **Dual-envelope onset detector** comparing a **fast envelope (~2 ms)** against a **slow envelope (~40 ms)**. A trigger fires when `fast - slow` exceeds the configured threshold (preventing continuous buzzing during sustained bass tracks).
     3. **Intensity classifier + cooldown gate** mapping peak onset magnitude to either `light_waveform_id` or `heavy_waveform_id`, enforcing a configurable **minimum cooldown (floor: 16 ms, typical: 16–30 ms)** so events never flood the 125 Hz wireless link or queue stale pulses.
   - Dispatches `play(waveform_id)` fire-and-forget via HID++ long report `0x11`, and performs periodic non-blocking RX reads to drain device responses/notifications without stalling writes.
3. **Control Plane (Tauri main thread + background watcher):**
   - Completely detached from the audio and DSP loops.
   - Writes updated DSP parameters directly into `AtomicConfig`.
   - Sends HID++ `fn=2 set_configuration` **only** when global intensity or enable state actually changes.
   - Runs `ActiveAppDetector` at low frequency (**~1 Hz**) to switch profiles automatically when the foreground game changes.

### 3.2 `AtomicConfig` Contract
`AtomicConfig` stores all hot-path parameters using atomic primitives (`AtomicBool`, `AtomicU32` with `f32::to_bits`/`from_bits`, `AtomicU8`):
- `enabled: bool`
- `lowpass_hz: f32` (clamped `30.0..=160.0`)
- `threshold: f32` (normalized sensitivity)
- `cooldown_ms: u32` (clamped `16..=500`)
- `heavy_threshold_multiplier: f32` (ratio over `threshold` distinguishing light vs heavy impacts; default `1.8`)
- `light_waveform_id: u8`
- `heavy_waveform_id: u8`
- `intensity: u8` (device-side configuration, synced off-hot-path via `fn=2`)

### 3.3 End-to-End Latency Budget

| Stage | Target Latency | Notes |
| :--- | :---: | :--- |
| OS Audio Capture | 3–10 ms | WASAPI event-driven / PipeWire quantum / CoreAudio IOProc |
| DSP Pipeline (128–256 samples) | < 0.2 ms CPU | Biquad + dual envelope + classifier + cooldown (no allocations) |
| Raw HID++ Dispatch | < 0.5 ms I/O | Direct `hidapi` non-blocking `0x11` write (`fn=4`) |
| Wireless Link (Logi Bolt / BLE) | 0–8 ms | Hard-capped by MX Master 4 125 Hz polling interval |
| **Total Estimated Latency** | **~8–19 ms** | Compared to **~50–70+ ms** through Logi Options+ SDK |

---

## 4. HID++ 2.0 `0x19b0` Wire Protocol Contract

All commands use **HID++ 2.0 long reports (`0x11`, 20 bytes)** framed as:

```text
[0x11, device_index, feature_index, (function_id << 4) | software_id, param_0 .. param_15]
```

### 4.1 Connection Handshake (Off the Hot Path)
On initial connection and every reconnect, `HidppMx4Sink` executes:
1. **Feature Discovery (`IRoot` `0x0000`, `fn=0`):** Query feature ID `0x19b0` to resolve the device's dynamic `feature_index`. The slot index is **never hardcoded**.
2. **Capabilities Query (`0x19b0`, `fn=0 get_capabilities`):** Read the firmware-reported supported waveform bitmask (e.g., `0x7fff` indicates waveform IDs `0..=14` / 15 patterns depending on bit indexing verified against the connected firmware). Store the discovered list in device status for UI/CLI auditioning.
3. **Configuration Sync (`0x19b0`, `fn=1 get_configuration` / `fn=2 set_configuration`):** Read current flags and intensity, then apply the active profile's master enable flag and intensity level.
4. **Status Check (`0x19b0`, `fn=3 get_haptic_status`):** Confirm the actuator reports ready before transitioning engine status to `Connected`.

### 4.2 Hot-Path Playback
- **Play Waveform (`0x19b0`, `fn=4 play`):** Write `[0x11, dev_idx, feat_idx, (0x04 << 4) | sw_id, waveform_id, 0x00, ...]`.
- Do **not** wait synchronously for an ACK on the DSP worker thread; drain pending RX frames non-blockingly on a bounded cadence so input buffers never fill.
- **Known baseline waveforms:**
  - `0x01` — `damp_state_change` (crisp confirmation pulse; default candidate for heavy impacts)
  - `0x04` — `subtle_collision` (light detent tick; default candidate for light impacts)
- All additional firmware-supported IDs returned by `get_capabilities()` are exposed dynamically so users can audition and bind them in profiles.

---

## 5. Profiles Schema & Desktop UI Scope

### 5.1 `profiles.toml` Schema
Stored in the OS standard configuration directory resolved by the `directories` crate (e.g., `%APPDATA%\mx4-game-haptics\profiles.toml` on Windows, `~/.config/mx4-game-haptics/profiles.toml` on Linux, `~/Library/Application Support/mx4-game-haptics/profiles.toml` on macOS).

```toml
active_mode = "auto" # "auto" | "manual"
selected_profile = "default"
audio_target = { kind = "system" } # or { kind = "process", executable = "cs2.exe" }

[profiles.default]
enabled = true
match_executables = []
lowpass_hz = 120.0
threshold = 0.22
heavy_threshold_multiplier = 1.8
cooldown_ms = 24
intensity = 75
light_waveform_id = 4
heavy_waveform_id = 1

[profiles.cs2]
enabled = true
match_executables = ["cs2.exe", "cs2"]
lowpass_hz = 140.0
threshold = 0.18
heavy_threshold_multiplier = 1.7
cooldown_ms = 18
intensity = 90
light_waveform_id = 4
heavy_waveform_id = 1
```

### 5.2 System Tray & On-Demand Window
- **System Tray Menu (always resident):**
  - Status line (`Connected — Logi Bolt`, `Connected — BLE`, or `Disconnected`).
  - Toggle `Enable / Pause Engine`.
  - Quick Profile switcher (`Auto` + defined profiles).
  - `Open Controls` (creates/focuses the WebView window).
  - `Quit` (cleanly stops audio stream, worker thread, and releases HID handle).
- **On-Demand Control Window (destroyed on close):**
  - **Diagnostics & Waveform Audition:** Connection status, dynamically discovered firmware waveform IDs from `get_capabilities()`, and a **"Test Pulse"** button for each waveform.
  - **Live DSP Controls:** Sensitivity (`threshold`), heavy impact ratio, low-pass cutoff (`Hz`), cooldown (`ms`), global hardware intensity, and light/heavy waveform selectors. Writes directly to `AtomicConfig` (intensity also triggers `fn=2`).
  - **Audio Source Selector:** System output loopback or specific process target (Windows 10/11 per-process loopback; other OSes degrade gracefully to system output if process selection is unavailable).
  - **Profile Manager:** Create, edit, delete, and assign executable matches for per-game profiles persisted to `profiles.toml`.

### 5.3 Tauri IPC Command Contract
| Command | Direction | Purpose |
| :--- | :--- | :--- |
| `get_status` | UI → Rust | Returns mouse connection state, transport type, discovered waveform IDs, active audio target, active profile, and permission warnings. |
| `test_waveform(waveform_id)` | UI → Rust | Fires a single `fn=4` pulse off the audio loop for hardware auditioning. |
| `update_live_params(params)` | UI → Rust | Updates `AtomicConfig` atomically; triggers `fn=2` only if `intensity` or `enabled` changed. |
| `list_audio_targets` | UI → Rust | Enumerates system output and selectable active audio processes (where supported by the OS). |
| `set_audio_target(target)` | UI → Rust | Switches capture stream cleanly and persists selection. |
| `list_profiles` / `save_profile` / `delete_profile` / `set_profile_mode` | UI → Rust | Full profile CRUD persisted via `ProfileStore` (`profiles.toml`). |
| `status_changed` (event) | Rust → UI | Pushes connection, permission, or auto-switched profile updates while the window is open. |

---

## 6. Error Handling & Platform Resilience

- **Mouse Disconnect / Sleep / Receiver Switch:** `HidppMx4Sink` never panics or blocks the audio thread. On write error or missing device, it transitions status to `Disconnected`, skips DSP dispatch writes cleanly, and retries discovery on a supervisor loop with exponential backoff (**1 s → 2 s → 5 s**, capped at 5 s). On reconnect, it executes the full `IRoot → 0x19b0` handshake before resuming playback.
- **Audio Device Change / Route Invalidation:** Detects OS stream invalidation (`AUDCLNT_E_DEVICE_INVALIDATED` on Windows WASAPI, PipeWire node destruction/removal on Linux, CoreAudio route change on macOS) and automatically rebuilds the capture stream using the current `AtomicConfig` without dropping profile settings.
- **Actionable OS Permission Guidance:**
  - **Linux:** If opening `/dev/hidraw*` fails with permission denied, surface a status warning with the exact `udev` rule (`uaccess`) snippet required for Logitech VID `0x046d`.
  - **macOS (14.2+):** If CoreAudio Process Tap returns denied/silent frames due to TCC (`kTCCServiceAudioCapture`), surface guidance explaining System Settings audio-capture consent and code-signing requirements for local development builds.

---

## 7. Verification & Testing Strategy

1. **Unit Tests in `haptics-core` (TDD, zero hardware):**
   - **Biquad filter:** Verify attenuation of high-frequency steady tones (e.g., 2 kHz) and pass-through of low-frequency impulses (e.g., 60–100 Hz).
   - **Onset detector & classifier:** Verify synthetic gunshot-like impulses trigger `light`/`heavy` events accurately, steady constant bass stays below sustained re-trigger threshold, and silence emits zero events.
   - **Cooldown gate:** Verify rapid impulse bursts closer than `cooldown_ms` are suppressed cleanly.
   - **HID++ `0x19b0` codec:** Byte-by-byte encode/decode tests for `IRoot (0x0000)` lookup, `fn=0 get_capabilities`, `fn=1 get_configuration`, `fn=2 set_configuration`, `fn=3 get_haptic_status`, and `fn=4 play` (`0x11` long report).
2. **Deterministic Integration Tests (`haptics-hal::mock`):**
   - Wire `SyntheticAudioSource → RingBuffer → DSP Worker → MockHapticSink` and assert exact event counts, waveform mappings, zero spurious triggers, and measured **DSP + encoding time < 1 ms** per block.
3. **Physical Hardware Verification (`haptics-cli` & UI):**
   - Run `haptics-cli probe` to confirm the real MX Master 4 `0x19b0` slot index and firmware waveform bitmask.
   - Audition each supported waveform via `haptics-cli play <id>` and the UI **"Test Pulse"** control to validate final light/heavy default IDs against physical feel.

---

## 8. Environment Prerequisites & Delivery Phases

### 8.1 Verified Windows Host State
- **Already installed:** `node`, `pnpm`, **Microsoft Edge WebView2 Runtime** (`159.0.4402.78`), Visual Studio Community 2026 shell, `gcc` (Scoop).
- **Required before Rust/Tauri compilation:**
  - Install Rust toolchain via `rustup` (`stable-x86_64-pc-windows-msvc`).
  - Install the Visual Studio C++ workload component (`Microsoft.VisualStudio.Component.VC.Tools.x86.x64` + Windows SDK).

### 8.2 Phased Delivery Scope
1. **Phase 1 — Workspace & `haptics-core` (TDD):** Scaffold Cargo workspace along with root `.editorconfig`, `rustfmt.toml`, `clippy.toml`, and `[workspace.lints.clippy]`; implement ports, `AtomicConfig`, Biquad + onset DSP, HID++ 2.0 `0x19b0` codec, and SPSC engine loop with full unit test coverage.
2. **Phase 2 — `haptics-hal` Mocks, Windows Backends & `haptics-cli`:** Add `MockHapticSink`/`SyntheticAudioSource`, integration latency benchmark, `HidppMx4Sink` (`hidapi`), Windows WASAPI loopback (+ per-process loopback), and `haptics-cli` (`probe`, `play`, `bench`) for early hardware validation.
3. **Phase 3 — Linux/macOS HAL & Profiles:** Add PipeWire (Linux) and CoreAudio Process Tap (macOS 14.2+) capture adapters, TOML `ProfileStore`, and ~1 Hz `ActiveAppDetector`.
4. **Phase 4 — `apps/desktop` (Tauri v2 Tray + UI):** Implement System Tray lifecycle, on-demand WebView window creation/destruction, IPC command handlers, diagnostics/test pulse view, live DSP sliders, audio source selector, and profile manager.

### 8.3 Execution & Orchestration Strategy
- Implementation tasks will be coordinated via **Orca `/orchestration`** using `orca orchestration worker-start --environment local --worktree current`.
- Bounded implementation tasks will be delegated to **`--agent opencode --model opencode-go/deepseek-v4.1-flash --effort max`** (verified locally on OpenCode v2.6.7).
- The coordinator reviews each worker's diff against the architecture boundaries and complexity guardrails, and verifies tests and Clippy checks between tasks before advancing.

---

## 9. Code Quality, Complexity & Formatting Standards

### 9.1 Editor & Formatting (`.editorconfig` + `rustfmt.toml`)
- Root **`.editorconfig`**:
  - Global defaults: `charset = utf-8`, `end_of_line = lf`, `insert_final_newline = true`, `trim_trailing_whitespace = true`.
  - `*.rs` and `*.toml`: 4-space indentation.
  - `*.ts`, `*.tsx`, `*.css`, `*.json`, `*.yml`, and `*.md`: 2-space indentation.
- Root **`rustfmt.toml`** enforces consistent formatting across Windows, Linux, and macOS (line-ending normalization and canonical Rust style).

### 9.2 Automated Complexity Guardrails (`clippy.toml` + `[workspace.lints.clippy]`)
- Root **`clippy.toml`**:
  - `cognitive-complexity-threshold = 10`
  - `too-many-lines-threshold = 40`
- Root **`Cargo.toml` (`[workspace.lints.clippy]`)** enables `all`, `cognitive_complexity`, and `too_many_lines` so violations fail verification consistently.
- Standard verification gate: `cargo clippy --workspace --all-targets -- -D warnings`.

### 9.3 Algorithmic Complexity Invariant (Hot Path)
- **DSP pipeline:** Strictly **O(1) per sample** (O(N) linear per fixed 128–256 sample block) with zero heap allocations and zero locks.
- **HID++ pulse dispatch:** Strictly **O(1) per pulse** with zero synchronous blocking waits on the worker thread.

### 9.4 Module & File Sizing Guideline
- Target **~80–120 lines per production source file**, keeping a single clear responsibility per module.
- Place unit and integration tests in dedicated test files (`tests/` or sibling `*_tests.rs` modules) so production files stay focused and easy to read.
- Do **not** artificially split a cohesive unit or remove whitespace/clarity solely to hit an arbitrary line count.

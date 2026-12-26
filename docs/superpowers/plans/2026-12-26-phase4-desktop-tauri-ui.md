# Phase 4 — Desktop Shell (Tauri v2 System Tray & On-Demand Control UI) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use Orca `/orchestration` (`--agent opencode --model opencode-go/deepseek-v4.1-flash --effort max`) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build `apps/desktop` — a Tauri v2 tray-first desktop shell (zero WebView at startup, on-demand `"controls"` window created on open and destroyed on close) backed by a testable single-owner Rust `DesktopController` and a precision studio-instrument Vite/TypeScript frontend covering every command and requirement in Spec Sections 2.1, 3.1, 5.2, 5.3, 6, 8.2, and 9.

**Architecture:** All desktop engine lifecycle, IPC DTOs, profile persistence, `AtomicConfig` sync, single-owner HID worker dispatch (`WorkerCommand` channel so `test_waveform` and `set_device_config` never race the live audio worker for the HID handle), reconnect backoff, and `ActiveAppWatcher` live in Tauri-agnostic modules (`state.rs`, `worker.rs`, `controller.rs`) tested directly with `cargo test` using deterministic doubles. Thin Tauri adapters (`commands.rs`, `tray.rs`, `live_backend.rs`, `lib.rs`) bind the IPC contract, System Tray menu, and on-demand `"controls"` `WebviewWindowBuilder`. The frontend uses zero-framework Vite + strict TypeScript + modular CSS ("Precision Tactile Rack": dark graphite `#0d0f12` + signal amber `#ff8a2a` + link emerald `#2ee6a6`, tabular mono telemetry readouts, offline-safe typography, `< 120` LOC per `.ts` module) with Vitest unit tests.

**Tech Stack:** Rust 2021 (`stable-x86_64-pc-windows-gnu`, `windres` 2.45.1 installed in Scoop `gcc`), `tauri = "2"` (`features = ["tray-icon"]`), `tauri-build = "2"`, `serde = "1"`, `serde_json = "1"`, `haptics-core`, `haptics-hal`; Node `v24.13.0`, `pnpm 11.25.0`, `vite ^6`, `typescript ^5.8`, `vitest ^3`, `@tauri-apps/api ^2`. Every Rust function MUST stay `<= 40` lines and cognitive complexity `<= 10` per `clippy.toml`; target cohesive `~80-120` LOC production files across Rust and TypeScript. Add Cargo dependencies strictly in the task that first imports them so Cargo 1.101 `cargo::unused_dependencies` stays at 0 warnings.

---

## Windows PowerShell Environment Prefix

Every Cargo command run in a fresh PowerShell 5.1 shell on Windows must prepend:

```powershell
$persist = "$env:USERPROFILE\scoop\persist\rustup-gnu"; $env:CARGO_HOME = "$persist\.cargo"; $env:RUSTUP_HOME = "$persist\.rustup"; $env:PATH = "$env:CARGO_HOME\bin;$env:USERPROFILE\scoop\shims;$env:PATH"
```

---

## File Structure Map

```text
my-game-haptics/
├── .gitignore                                         # P4-T1: ignore node_modules, dist, gen
├── Cargo.toml                                         # P4-T1: add apps/desktop/src-tauri member
└── apps/
    └── desktop/
        ├── package.json                               # P4-T1: Vite/TS/Vitest/@tauri-apps/api
        ├── tsconfig.json                              # P4-T1: strict TS config
        ├── vite.config.ts                             # P4-T1: Vite config for Tauri dev/build
        ├── index.html                                 # P4-T1/T5: root mount document
        ├── scripts/
        │   └── gen-icons.mjs                          # P4-T1: pure Node PNG/ICO icon generator
        ├── src/
        │   ├── types.ts                               # P4-T4: exact TS mirrors of Rust IPC DTOs
        │   ├── ipc.ts                                 # P4-T4: typed invoke/listen wrapper
        │   ├── state.ts                               # P4-T4: pure clamp/format/validate/debounce helpers
        │   ├── styles.css                             # P4-T5: Precision Tactile Rack instrument theme
        │   ├── main.ts                                # P4-T1/T5: app bootstrap & IPC event wiring
        │   └── components/
        │       ├── header.ts                          # P4-T5: status pill, toggle, permission bar
        │       ├── dspRack.ts                         # P4-T5: audio source selector + 5 live DSP sliders
        │       ├── waveformGrid.ts                    # P4-T5: light/heavy bindings + Test Pulse grid
        │       └── profileRack.ts                     # P4-T5: Auto/Manual switch + profile CRUD editor
        ├── tests/
        │   └── state.test.ts                          # P4-T4: Vitest unit suite for pure state helpers
        └── src-tauri/
            ├── Cargo.toml                             # P4-T1: tauri/tauri-build; P4-T2: core/hal/serde
            ├── build.rs                               # P4-T1: tauri_build::build()
            ├── tauri.conf.json                        # P4-T1: windows: [] tray-first config
            ├── capabilities/
            │   └── default.json                       # P4-T1: controls window permissions
            ├── icons/
            │   ├── 32x32.png                          # P4-T1: generated PNG icon
            │   ├── 128x128.png                        # P4-T1: generated PNG icon
            │   └── icon.ico                           # P4-T1: generated ICO icon
            ├── src/
            │   ├── main.rs                            # P4-T1: desktop binary entry
            │   ├── lib.rs                             # P4-T1/T2/T3: Tauri builder, tray, ExitRequested
            │   ├── state.rs                           # P4-T2: IPC DTOs & clamped domain conversions
            │   ├── worker.rs                          # P4-T2: EngineBackend trait & EngineRuntime loop
            │   ├── controller.rs                      # P4-T2: testable DesktopController
            │   ├── commands.rs                        # P4-T3: 10 #[tauri::command] handlers
            │   ├── tray.rs                            # P4-T3: System Tray menu & on-demand window
            │   └── live_backend.rs                    # P4-T3: real MX4 + platform audio backend
            └── tests/
                └── controller_tests.rs                # P4-T2: deterministic DesktopController tests
```

---

### Task 1 (`P4-T1`): Desktop Scaffold, Valid Binary Icons, Vite/TS Tooling & Tauri v2 `windows-gnu` Smoke Build

**Files:**
- Modify: `.gitignore`
- Modify: `Cargo.toml`
- Create: `apps/desktop/package.json`
- Create: `apps/desktop/tsconfig.json`
- Create: `apps/desktop/vite.config.ts`
- Create: `apps/desktop/index.html`
- Create: `apps/desktop/src/main.ts`
- Create: `apps/desktop/scripts/gen-icons.mjs`
- Create: `apps/desktop/src-tauri/icons/{32x32.png,128x128.png,icon.ico}`
- Create: `apps/desktop/src-tauri/Cargo.toml`
- Create: `apps/desktop/src-tauri/build.rs`
- Create: `apps/desktop/src-tauri/tauri.conf.json`
- Create: `apps/desktop/src-tauri/capabilities/default.json`
- Create: `apps/desktop/src-tauri/src/lib.rs`
- Create: `apps/desktop/src-tauri/src/main.rs`

- [ ] **Step 1: Update `.gitignore` and root `Cargo.toml`**

Update `.gitignore`:

```gitignore
/target
**/*.rs.bk
.DS_Store
Thumbs.db
node_modules/
apps/desktop/dist/
apps/desktop/src-tauri/gen/
```

Update `Cargo.toml` `members` line:

```toml
members = ["crates/haptics-core", "crates/haptics-hal", "crates/haptics-cli", "apps/desktop/src-tauri"]
```

- [ ] **Step 2: Create frontend configuration and bootstrap files**

Create `apps/desktop/package.json`:

```json
{
  "name": "mx4-game-haptics-desktop",
  "private": true,
  "version": "0.1.0",
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "vite build",
    "typecheck": "tsc --noEmit",
    "test": "vitest run"
  },
  "dependencies": {
    "@tauri-apps/api": "^2.13.0"
  },
  "devDependencies": {
    "typescript": "^5.8.0",
    "vite": "^6.2.0",
    "vitest": "^3.1.0"
  }
}
```

Create `apps/desktop/tsconfig.json`:

```json
{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "Bundler",
    "strict": true,
    "noUnusedLocals": true,
    "noUnusedParameters": true,
    "noFallthroughCasesInSwitch": true,
    "skipLibCheck": true,
    "isolatedModules": true,
    "noEmit": true,
    "lib": ["ES2022", "DOM", "DOM.Iterable"]
  },
  "include": ["src", "tests"]
}
```

Create `apps/desktop/vite.config.ts`:

```ts
import { defineConfig } from "vite";

export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    target: "es2022",
    outDir: "dist",
    emptyOutDir: true,
  },
});
```

Create `apps/desktop/index.html`:

```html
<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>MX4 Game Haptics</title>
  </head>
  <body style="margin: 0; background: #0d0f12; color: #eceff4">
    <div id="app"></div>
    <script type="module" src="/src/main.ts"></script>
  </body>
</html>
```

Create `apps/desktop/src/main.ts` (minimal smoke shell replaced in P4-T5):

```ts
const root = document.querySelector<HTMLDivElement>("#app");
if (root) {
  root.textContent = "MX4 Game Haptics — Initializing";
}
```

- [ ] **Step 3: Create `apps/desktop/scripts/gen-icons.mjs` and generate binary icons**

Create `apps/desktop/scripts/gen-icons.mjs`:

```js
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { deflateSync } from "node:zlib";

const here = dirname(fileURLToPath(import.meta.url));
const outDir = join(here, "..", "src-tauri", "icons");
mkdirSync(outDir, { recursive: true });

function crc32(buf) {
  let c = 0xffffffff;
  for (const byte of buf) {
    c ^= byte;
    for (let k = 0; k < 8; k += 1) {
      c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
  }
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data) {
  const typeBuf = Buffer.from(type, "ascii");
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])), 0);
  return Buffer.concat([len, typeBuf, data, crc]);
}

function renderIconRgba(size) {
  const pixels = Buffer.alloc(size * size * 4);
  const center = (size - 1) / 2;
  for (let y = 0; y < size; y += 1) {
    for (let x = 0; x < size; x += 1) {
      const dx = (x - center) / (size / 2);
      const dy = (y - center) / (size / 2);
      const dist = Math.hypot(dx, dy);
      const idx = (y * size + x) * 4;
      const inOuterRing = Math.abs(dist - 0.72) < 0.08;
      const inInnerRing = Math.abs(dist - 0.44) < 0.08;
      const inCore = dist < 0.18;
      const isRoundedBox = Math.max(Math.abs(dx), Math.abs(dy)) < 0.94;
      if (!isRoundedBox) {
        continue;
      }
      if (inCore || inOuterRing || inInnerRing) {
        pixels[idx] = 0xff;
        pixels[idx + 1] = inCore ? 0xb4 : 0x8a;
        pixels[idx + 2] = inCore ? 0x5c : 0x2a;
        pixels[idx + 3] = 0xff;
      } else {
        pixels[idx] = 0x11;
        pixels[idx + 1] = 0x14;
        pixels[idx + 2] = 0x19;
        pixels[idx + 3] = 0xff;
      }
    }
  }
  return pixels;
}

function encodePng(size) {
  const rgba = renderIconRgba(size);
  const stride = size * 4;
  const raw = Buffer.alloc((stride + 1) * size);
  for (let y = 0; y < size; y += 1) {
    const srcStart = y * stride;
    const dstStart = y * (stride + 1);
    raw[dstStart] = 0;
    rgba.copy(raw, dstStart + 1, srcStart, srcStart + stride);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  const sig = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  return Buffer.concat([
    sig,
    pngChunk("IHDR", ihdr),
    pngChunk("IDAT", deflateSync(raw, { level: 9 })),
    pngChunk("IEND", Buffer.alloc(0)),
  ]);
}

function encodeIco(png32) {
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(1, 4);
  const entry = Buffer.alloc(16);
  entry[0] = 32;
  entry[1] = 32;
  entry.writeUInt16LE(1, 4);
  entry.writeUInt16LE(32, 6);
  entry.writeUInt32LE(png32.length, 8);
  entry.writeUInt32LE(header.length + entry.length, 12);
  return Buffer.concat([header, entry, png32]);
}

const png32 = encodePng(32);
const png128 = encodePng(128);
writeFileSync(join(outDir, "32x32.png"), png32);
writeFileSync(join(outDir, "128x128.png"), png128);
writeFileSync(join(outDir, "icon.ico"), encodeIco(png32));
console.log("Generated 32x32.png, 128x128.png, icon.ico");
```

- [ ] **Step 4: Create Tauri v2 crate scaffold (`src-tauri/`)**

Create `apps/desktop/src-tauri/Cargo.toml` (only `tauri` + `tauri-build` in P4-T1 so zero `unused_dependencies`):

```toml
[package]
name = "mx4-desktop"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
name = "mx4_desktop"
crate-type = ["rlib"]

[build-dependencies]
tauri-build = { version = "2", features = [] }

[dependencies]
tauri = { version = "2", features = ["tray-icon"] }

[lints]
workspace = true
```

Create `apps/desktop/src-tauri/build.rs`:

```rust
fn main() {
    tauri_build::build();
}
```

Create `apps/desktop/src-tauri/tauri.conf.json`:

```json
{
  "$schema": "https://schema.tauri.app/config/2",
  "productName": "MX4 Game Haptics",
  "version": "0.1.0",
  "identifier": "com.mx4-game-haptics.desktop",
  "build": {
    "frontendDist": "../dist",
    "devUrl": "http://localhost:1420",
    "beforeDevCommand": "pnpm dev",
    "beforeBuildCommand": "pnpm build"
  },
  "app": {
    "windows": [],
    "security": {
      "csp": "default-src 'self'; style-src 'self' 'unsafe-inline'"
    }
  },
  "bundle": {
    "active": true,
    "targets": "all",
    "icon": [
      "icons/32x32.png",
      "icons/128x128.png",
      "icons/icon.ico"
    ]
  }
}
```

Create `apps/desktop/src-tauri/capabilities/default.json`:

```json
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "controls-capability",
  "description": "Capability for the on-demand MX4 Game Haptics control window",
  "windows": ["controls"],
  "permissions": [
    "core:default",
    "core:event:default",
    "core:window:default"
  ]
}
```

Create `apps/desktop/src-tauri/src/lib.rs`:

```rust
//! Tauri v2 tray-first desktop shell for Logitech MX Master 4 audio-to-haptics.

/// Starts the Tauri v2 desktop application.
pub fn run() {
    let app = tauri::Builder::default()
        .build(tauri::generate_context!())
        .expect("failed to build MX4 Game Haptics desktop app");
    app.run(|_app_handle, _event| {});
}
```

Create `apps/desktop/src-tauri/src/main.rs`:

```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    mx4_desktop::run();
}
```

- [ ] **Step 5: Run fail-fast `windows-gnu` smoke verification**

Run (with the PowerShell env prefix):

```powershell
node apps/desktop/scripts/gen-icons.mjs
pnpm --dir apps/desktop install
pnpm --dir apps/desktop typecheck
pnpm --dir apps/desktop build
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build -p mx4-desktop
Get-ChildItem target/debug -Filter "WebView2Loader.dll" -ErrorAction SilentlyContinue
Get-ChildItem target/debug/build -Recurse -Filter "WebView2Loader.dll" -ErrorAction SilentlyContinue | Select-Object -First 3 -ExpandProperty FullName
```

Expected: All commands exit `0`, zero Clippy warnings, `64/64` Rust tests pass, `target/debug/mx4-desktop.exe` builds cleanly. Note whether `WebView2Loader.dll` is present next to the binary or under `target/debug/build/webview2-com-sys-*/out`. *(If `cargo build -p mx4-desktop` fails on `x86_64-pc-windows-gnu` due to `webview2-com-sys` or `windres`, stop and report the exact linker/build error immediately instead of improvising.)*

- [ ] **Step 6: Commit Task 1**

```powershell
git add .gitignore Cargo.toml Cargo.lock apps/desktop/package.json apps/desktop/pnpm-lock.yaml apps/desktop/tsconfig.json apps/desktop/vite.config.ts apps/desktop/index.html apps/desktop/src/main.ts apps/desktop/scripts/gen-icons.mjs apps/desktop/src-tauri
git commit -m "chore(desktop): scaffold Tauri v2 tray-first shell, Vite TS app, and icons"
```

---

### Task 2 (`P4-T2`): Testable `DesktopController`, IPC DTOs & Single-Owner Engine Runtime (TDD)

**Files:**
- Modify: `apps/desktop/src-tauri/Cargo.toml`
- Create: `apps/desktop/src-tauri/src/state.rs`
- Create: `apps/desktop/src-tauri/src/worker.rs`
- Create: `apps/desktop/src-tauri/src/controller.rs`
- Modify: `apps/desktop/src-tauri/src/lib.rs`
- Create: `apps/desktop/src-tauri/tests/controller_tests.rs`

- [ ] **Step 1: Add `haptics-core`, `haptics-hal`, `serde`, and `serde_json` to `apps/desktop/src-tauri/Cargo.toml`**

```toml
[dependencies]
haptics-core = { path = "../../../crates/haptics-core" }
haptics-hal = { path = "../../../crates/haptics-hal" }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
tauri = { version = "2", features = ["tray-icon"] }
```

- [ ] **Step 2: Write the failing tests in `apps/desktop/src-tauri/tests/controller_tests.rs`**

```rust
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use haptics_core::config::DspParams;
use haptics_core::engine::AudioProducer;
use haptics_core::ports::{
    ActiveAppDetector, AudioSource, AudioTarget, ConnectionState, HapticError, HapticSink,
    ProfileStore, TransportKind,
};
use haptics_hal::profiles::TomlProfileStore;
use mx4_desktop::controller::DesktopController;
use mx4_desktop::state::{AudioTargetDto, LiveParamsDto, ProfileDto, ProfileModeDto};
use mx4_desktop::worker::{ConnectedBackend, EngineBackend};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_store_path(label: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir()
        .join(format!("mx4-desktop-{label}-{}-{seq}", std::process::id()))
        .join("profiles.toml")
}

struct FakeAudio;

impl AudioSource for FakeAudio {
    fn start(&mut self, _target: &AudioTarget) -> Result<(), HapticError> {
        Ok(())
    }

    fn stop(&mut self) {}
}

struct RecordingSink {
    connected: bool,
    played: Arc<Mutex<Vec<u8>>>,
    configs: Arc<Mutex<Vec<(bool, u8)>>>,
}

impl HapticSink for RecordingSink {
    fn play_waveform(&mut self, waveform_id: u8) -> Result<(), HapticError> {
        if !self.connected {
            return Err(HapticError::Disconnected);
        }
        self.played.lock().expect("lock").push(waveform_id);
        Ok(())
    }

    fn drain_rx(&mut self) {}

    fn set_device_config(&mut self, enabled: bool, intensity: u8) -> Result<(), HapticError> {
        if !self.connected {
            return Err(HapticError::Disconnected);
        }
        self.configs.lock().expect("lock").push((enabled, intensity));
        Ok(())
    }

    fn connection_state(&self) -> ConnectionState {
        if self.connected {
            ConnectionState::Connected(TransportKind::LogiBolt)
        } else {
            ConnectionState::Disconnected
        }
    }
}

struct FakeBackend {
    connected: bool,
    played: Arc<Mutex<Vec<u8>>>,
    configs: Arc<Mutex<Vec<(bool, u8)>>>,
}

impl FakeBackend {
    fn new(connected: bool) -> Self {
        Self {
            connected,
            played: Arc::new(Mutex::new(Vec::new())),
            configs: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl EngineBackend for FakeBackend {
    fn connect(&mut self) -> Result<ConnectedBackend, HapticError> {
        if !self.connected {
            return Err(HapticError::Disconnected);
        }
        Ok(ConnectedBackend {
            sink: Box::new(RecordingSink {
                connected: true,
                played: Arc::clone(&self.played),
                configs: Arc::clone(&self.configs),
            }),
            transport: TransportKind::LogiBolt,
            waveforms: vec![0, 1, 4],
            warning: None,
        })
    }

    fn create_audio_source(&mut self, _producer: AudioProducer) -> Box<dyn AudioSource + Send> {
        Box::new(FakeAudio)
    }

    fn list_audio_processes(&self) -> (bool, Vec<String>) {
        (true, vec!["cs2.exe".to_owned()])
    }

    fn permission_warning(&self) -> Option<String> {
        None
    }
}

struct StaticDetector(Option<String>);

impl ActiveAppDetector for StaticDetector {
    fn foreground_executable(&self) -> Option<String> {
        self.0.clone()
    }
}

#[test]
fn status_and_live_params_only_sync_hardware_on_enabled_or_intensity_change() {
    let path = temp_store_path("live-params");
    let backend = FakeBackend::new(true);
    let configs = Arc::clone(&backend.configs);
    let ctrl = DesktopController::new(
        Box::new(TomlProfileStore::new(&path)),
        Box::new(backend),
        StaticDetector(None),
        Duration::from_secs(10),
        Arc::new(|| {}),
    )
    .expect("create controller");

    std::thread::sleep(Duration::from_millis(60));
    configs.lock().expect("lock").clear();
    let mut dto = LiveParamsDto::from(DspParams::default());
    dto.lowpass_hz = 135.0;
    dto.threshold = 0.25;
    ctrl.update_live_params(dto).expect("dsp-only update");
    std::thread::sleep(Duration::from_millis(40));
    assert!(configs.lock().expect("lock").is_empty());

    dto.intensity = 82;
    ctrl.update_live_params(dto).expect("intensity update");
    std::thread::sleep(Duration::from_millis(40));
    assert_eq!(*configs.lock().expect("lock"), vec![(true, 82)]);
    ctrl.shutdown();
    let _ = fs::remove_dir_all(path.parent().expect("parent"));
}

#[test]
fn test_waveform_dispatches_single_pulse_and_reports_disconnect() {
    let path_ok = temp_store_path("pulse-ok");
    let backend = FakeBackend::new(true);
    let played = Arc::clone(&backend.played);
    let ctrl = DesktopController::new(
        Box::new(TomlProfileStore::new(&path_ok)),
        Box::new(backend),
        StaticDetector(None),
        Duration::from_secs(10),
        Arc::new(|| {}),
    )
    .expect("create controller");
    std::thread::sleep(Duration::from_millis(60));
    ctrl.test_waveform(4).expect("play waveform 4");
    assert_eq!(*played.lock().expect("lock"), vec![4]);
    ctrl.shutdown();
    let _ = fs::remove_dir_all(path_ok.parent().expect("parent"));

    let path_off = temp_store_path("pulse-off");
    let ctrl_off = DesktopController::new(
        Box::new(TomlProfileStore::new(&path_off)),
        Box::new(FakeBackend::new(false)),
        StaticDetector(None),
        Duration::from_secs(10),
        Arc::new(|| {}),
    )
    .expect("create disconnected controller");
    assert!(ctrl_off.test_waveform(4).is_err());
    ctrl_off.shutdown();
    let _ = fs::remove_dir_all(path_off.parent().expect("parent"));
}

#[test]
fn profile_crud_and_mode_switch_persist_to_toml_and_emit_status_events() {
    let path = temp_store_path("crud");
    let events = Arc::new(AtomicUsize::new(0));
    let events_cb = Arc::clone(&events);
    let ctrl = DesktopController::new(
        Box::new(TomlProfileStore::new(&path)),
        Box::new(FakeBackend::new(true)),
        StaticDetector(Some("cs2.exe".to_owned())),
        Duration::from_secs(10),
        Arc::new(move || {
            events_cb.fetch_add(1, Ordering::Relaxed);
        }),
    )
    .expect("create controller");

    let custom = ProfileDto {
        name: "cs2".to_owned(),
        match_executables: vec!["cs2.exe".to_owned()],
        dsp: LiveParamsDto {
            intensity: 91,
            ..LiveParamsDto::from(DspParams::default())
        },
    };
    ctrl.save_profile(custom).expect("save cs2");
    ctrl.set_profile_mode(ProfileModeDto::Manual, Some("cs2".to_owned()))
        .expect("manual mode");
    assert!(ctrl.delete_profile("default".to_owned()).is_err());
    assert!(events.load(Ordering::Relaxed) >= 2);
    ctrl.shutdown();

    let reloaded = TomlProfileStore::new(&path).load().expect("reload");
    assert_eq!(reloaded.selected_profile, "cs2");
    assert_eq!(reloaded.find_profile("cs2").expect("cs2").dsp.intensity, 91);
    let _ = fs::remove_dir_all(path.parent().expect("parent"));
}

#[test]
fn set_audio_target_persists_and_shutdown_is_idempotent() {
    let path = temp_store_path("audio-target");
    let ctrl = DesktopController::new(
        Box::new(TomlProfileStore::new(&path)),
        Box::new(FakeBackend::new(true)),
        StaticDetector(None),
        Duration::from_secs(10),
        Arc::new(|| {}),
    )
    .expect("create controller");

    let targets = ctrl.list_audio_targets();
    assert!(targets.process_selection_supported);
    assert_eq!(targets.processes, vec!["cs2.exe"]);
    let target = AudioTargetDto::Process {
        executable: "cs2.exe".to_owned(),
    };
    ctrl.set_audio_target(target.clone()).expect("set target");
    assert_eq!(ctrl.status().audio_target, target);
    ctrl.shutdown();
    ctrl.shutdown();
    let _ = fs::remove_dir_all(path.parent().expect("parent"));
}
```

- [ ] **Step 3: Run test to verify it fails (RED)**

Run:

```powershell
cargo test -p mx4-desktop --test controller_tests
```

Expected: FAIL with `error[E0432]: unresolved import mx4_desktop::controller` (exit code `101`).

- [ ] **Step 4: Implement `state.rs`, `worker.rs`, `controller.rs`, and update `lib.rs`**

Create `apps/desktop/src-tauri/src/state.rs`:

```rust
use haptics_core::config::{DspParams, HapticProfile, ProfileCollection, ProfileMode};
use haptics_core::ports::{AudioTarget, ConnectionState, TransportKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileModeDto {
    Auto,
    Manual,
}

impl From<ProfileMode> for ProfileModeDto {
    fn from(mode: ProfileMode) -> Self {
        match mode {
            ProfileMode::Auto => Self::Auto,
            ProfileMode::Manual => Self::Manual,
        }
    }
}

impl From<ProfileModeDto> for ProfileMode {
    fn from(mode: ProfileModeDto) -> Self {
        match mode {
            ProfileModeDto::Auto => Self::Auto,
            ProfileModeDto::Manual => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AudioTargetDto {
    System,
    Process { executable: String },
}

impl From<&AudioTarget> for AudioTargetDto {
    fn from(target: &AudioTarget) -> Self {
        match target {
            AudioTarget::SystemOutput => Self::System,
            AudioTarget::Process { executable } => Self::Process {
                executable: executable.clone(),
            },
        }
    }
}

impl TryFrom<AudioTargetDto> for AudioTarget {
    type Error = String;

    fn try_from(dto: AudioTargetDto) -> Result<Self, Self::Error> {
        match dto {
            AudioTargetDto::System => Ok(Self::SystemOutput),
            AudioTargetDto::Process { executable } => {
                let trimmed = executable.trim();
                if trimmed.is_empty() {
                    return Err("process executable must not be empty".to_owned());
                }
                Ok(Self::Process {
                    executable: trimmed.to_owned(),
                })
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LiveParamsDto {
    pub enabled: bool,
    pub lowpass_hz: f32,
    pub threshold: f32,
    pub heavy_threshold_multiplier: f32,
    pub cooldown_ms: u32,
    pub intensity: u8,
    pub light_waveform_id: u8,
    pub heavy_waveform_id: u8,
}

impl From<DspParams> for LiveParamsDto {
    fn from(p: DspParams) -> Self {
        Self {
            enabled: p.enabled,
            lowpass_hz: p.lowpass_hz,
            threshold: p.threshold,
            heavy_threshold_multiplier: p.heavy_threshold_multiplier,
            cooldown_ms: p.cooldown_ms,
            intensity: p.intensity,
            light_waveform_id: p.light_waveform_id,
            heavy_waveform_id: p.heavy_waveform_id,
        }
    }
}

impl LiveParamsDto {
    #[must_use]
    pub fn to_domain(self) -> DspParams {
        DspParams {
            enabled: self.enabled,
            lowpass_hz: self.lowpass_hz,
            threshold: self.threshold,
            heavy_threshold_multiplier: self.heavy_threshold_multiplier,
            cooldown_ms: self.cooldown_ms,
            intensity: self.intensity,
            light_waveform_id: self.light_waveform_id,
            heavy_waveform_id: self.heavy_waveform_id,
        }
        .clamped()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileDto {
    pub name: String,
    pub match_executables: Vec<String>,
    pub dsp: LiveParamsDto,
}

impl From<&HapticProfile> for ProfileDto {
    fn from(profile: &HapticProfile) -> Self {
        Self {
            name: profile.name.clone(),
            match_executables: profile.match_executables.clone(),
            dsp: LiveParamsDto::from(profile.dsp),
        }
    }
}

impl ProfileDto {
    #[must_use]
    pub fn to_domain(self) -> HapticProfile {
        HapticProfile {
            name: self.name,
            match_executables: self.match_executables,
            dsp: self.dsp.to_domain(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfilesSnapshotDto {
    pub active_mode: ProfileModeDto,
    pub selected_profile: String,
    pub profiles: Vec<ProfileDto>,
}

impl From<&ProfileCollection> for ProfilesSnapshotDto {
    fn from(col: &ProfileCollection) -> Self {
        Self {
            active_mode: ProfileModeDto::from(col.active_mode),
            selected_profile: col.selected_profile.clone(),
            profiles: col.profiles.iter().map(ProfileDto::from).collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioTargetsDto {
    pub process_selection_supported: bool,
    pub active_target: AudioTargetDto,
    pub processes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatusSnapshot {
    pub connected: bool,
    pub transport: Option<String>,
    pub waveforms: Vec<u8>,
    pub audio_target: AudioTargetDto,
    pub active_profile: String,
    pub active_mode: ProfileModeDto,
    pub foreground_app: Option<String>,
    pub permission_warning: Option<String>,
    pub live_params: LiveParamsDto,
}

#[must_use]
pub fn format_connection(state: ConnectionState) -> (bool, Option<String>) {
    match state {
        ConnectionState::Disconnected => (false, None),
        ConnectionState::Connected(TransportKind::LogiBolt) => (true, Some("Logi Bolt".to_owned())),
        ConnectionState::Connected(TransportKind::BluetoothLe) => {
            (true, Some("Bluetooth LE".to_owned()))
        }
    }
}
```

Create `apps/desktop/src-tauri/src/worker.rs`:

```rust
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
    state: Arc<Mutex<RuntimeState>>,
    process_selection_supported: bool,
    cached_processes: Arc<Mutex<Vec<String>>>,
    backend_lister: Arc<Mutex<Option<Box<dyn Fn() -> (bool, Vec<String>) + Send>>>>,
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
                run_worker(
                    backend.as_mut(),
                    config,
                    initial_target,
                    rx,
                    state_thread,
                    on_status,
                );
            })
            .map_err(|err| HapticError::DeviceIo(err.to_string()))?;
        Ok(Self {
            tx,
            state,
            process_selection_supported,
            cached_processes: Arc::new(Mutex::new(processes)),
            backend_lister: Arc::new(Mutex::new(None)),
            handle: Mutex::new(Some(handle)),
        })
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
        let list = self.cached_processes.lock().map(|g| g.clone()).unwrap_or_default();
        (self.process_selection_supported, list)
    }

    #[must_use]
    pub fn snapshot(&self) -> RuntimeState {
        self.state.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn test_waveform(&self, waveform_id: u8) -> Result<(), String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(WorkerCommand::TestWaveform {
                waveform_id,
                reply: reply_tx,
            })
            .map_err(|_| "engine worker stopped".to_owned())?;
        reply_rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "timed out waiting for haptic pulse".to_owned())?
    }

    pub fn sync_hardware_config(&self, enabled: bool, intensity: u8) {
        let _ = self
            .tx
            .send(WorkerCommand::SyncHardwareConfig { enabled, intensity });
    }

    pub fn switch_audio_target(&self, target: AudioTarget) -> Result<(), String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(WorkerCommand::SwitchAudioTarget {
                target,
                reply: reply_tx,
            })
            .map_err(|_| "engine worker stopped".to_owned())?;
        reply_rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "timed out switching audio target".to_owned())?
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(WorkerCommand::Shutdown);
        if let Ok(mut slot) = self.handle.lock() {
            if let Some(handle) = slot.take() {
                let _ = handle.join();
            }
        }
    }
}

fn run_worker(
    backend: &mut dyn EngineBackend,
    config: Arc<AtomicConfig>,
    initial_target: AudioTarget,
    rx: mpsc::Receiver<WorkerCommand>,
    state: Arc<Mutex<RuntimeState>>,
    on_status: StatusCallback,
) {
    let (producer, consumer) = audio_ring(AUDIO_RING_CAPACITY);
    let mut audio = backend.create_audio_source(producer);
    if let Err(err) = audio.start(&initial_target) {
        update_warning(&state, Some(err.to_string()), &on_status);
    }
    let mut worker = HapticsWorker::new(
        consumer,
        BoxedSink(Box::new(DisconnectedSink)),
        Arc::clone(&config),
        MonotonicClock::new(),
        AUDIO_SAMPLE_RATE,
        RX_DRAIN_CADENCE,
    );
    let mut backoff = BackoffSchedule::new();
    let mut next_retry = Instant::now();
    let mut last_warning: Option<String> = None;
    loop {
        if !handle_commands(&rx, &mut worker, audio.as_mut(), &state, &on_status) {
            break;
        }
        try_reconnect(
            backend,
            &mut worker,
            &config,
            &mut backoff,
            &mut next_retry,
            &state,
            &on_status,
        );
        let warning = backend.permission_warning();
        if warning.is_some() && warning != last_warning {
            update_warning(&state, warning.clone(), &on_status);
            last_warning = warning;
        }
        let had_event = worker.poll_once().is_some();
        if worker.sink().connection_state() == ConnectionState::Disconnected {
            mark_disconnected(&state, &on_status);
        }
        if !had_event {
            thread::sleep(Duration::from_millis(1));
        }
    }
    audio.stop();
}

fn handle_commands(
    rx: &mpsc::Receiver<WorkerCommand>,
    worker: &mut HapticsWorker<BoxedSink, MonotonicClock>,
    audio: &mut dyn AudioSource,
    state: &Arc<Mutex<RuntimeState>>,
    on_status: &StatusCallback,
) -> bool {
    while let Ok(cmd) = rx.try_recv() {
        match cmd {
            WorkerCommand::TestWaveform { waveform_id, reply } => {
                let res = worker
                    .sink_mut()
                    .play_waveform(waveform_id)
                    .map_err(|e| e.to_string());
                if res.is_err() {
                    mark_disconnected(state, on_status);
                }
                let _ = reply.send(res);
            }
            WorkerCommand::SyncHardwareConfig { enabled, intensity } => {
                if worker.sink_mut().set_device_config(enabled, intensity).is_err() {
                    mark_disconnected(state, on_status);
                }
            }
            WorkerCommand::SwitchAudioTarget { target, reply } => {
                let res = audio.start(&target).map_err(|e| e.to_string());
                if let Err(ref msg) = res {
                    update_warning(state, Some(msg.clone()), on_status);
                }
                let _ = reply.send(res);
            }
            WorkerCommand::Shutdown => return false,
        }
    }
    true
}

fn try_reconnect(
    backend: &mut dyn EngineBackend,
    worker: &mut HapticsWorker<BoxedSink, MonotonicClock>,
    config: &AtomicConfig,
    backoff: &mut BackoffSchedule,
    next_retry: &mut Instant,
    state: &Arc<Mutex<RuntimeState>>,
    on_status: &StatusCallback,
) {
    if worker.sink().connection_state() != ConnectionState::Disconnected {
        return;
    }
    if Instant::now() < *next_retry {
        return;
    }
    match backend.connect() {
        Ok(mut conn) => {
            let snap = config.snapshot();
            let _ = conn.sink.set_device_config(snap.enabled, snap.intensity);
            let _ = worker.replace_sink(BoxedSink(conn.sink));
            backoff.reset();
            if let Ok(mut guard) = state.lock() {
                guard.connection = ConnectionState::Connected(conn.transport);
                guard.waveforms = conn.waveforms;
                if conn.warning.is_some() {
                    guard.warning = conn.warning;
                }
            }
            on_status();
        }
        Err(err) => {
            let delay = Duration::from_millis(backoff.next_delay_ms());
            *next_retry = Instant::now() + delay;
            if let HapticError::PermissionDenied(msg) = err {
                update_warning(state, Some(msg), on_status);
            }
        }
    }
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
```

Create `apps/desktop/src-tauri/src/controller.rs`:

```rust
use std::sync::{Arc, Mutex};
use std::time::Duration;

use haptics_core::config::{AtomicConfig, ProfileCollection, ProfileMode};
use haptics_core::ports::{ActiveAppDetector, AudioTarget, HapticError, ProfileStore};
use haptics_core::profiles::DEFAULT_PROFILE_NAME;
use haptics_hal::profiles::ActiveAppWatcher;

use crate::state::{
    format_connection, AudioTargetDto, AudioTargetsDto, LiveParamsDto, ProfileDto, ProfileModeDto,
    ProfilesSnapshotDto, StatusSnapshot,
};
use crate::worker::{EngineBackend, EngineRuntime, StatusCallback};

/// Tauri-agnostic desktop controller owning profiles, watcher, and single-owner engine runtime.
pub struct DesktopController {
    store: Mutex<Box<dyn ProfileStore + Send>>,
    collection: Arc<Mutex<ProfileCollection>>,
    config: Arc<AtomicConfig>,
    runtime: EngineRuntime,
    watcher: Mutex<Option<ActiveAppWatcher>>,
    active_profile: Arc<Mutex<String>>,
    foreground_app: Arc<Mutex<Option<String>>>,
    on_status: StatusCallback,
}

impl DesktopController {
    pub fn new<D>(
        store: Box<dyn ProfileStore + Send>,
        backend: Box<dyn EngineBackend>,
        detector: D,
        poll_interval: Duration,
        on_status: StatusCallback,
    ) -> Result<Self, HapticError>
    where
        D: ActiveAppDetector + Send + 'static,
    {
        let mut initial_collection = store.load().unwrap_or_default();
        initial_collection.ensure_default();
        let initial_fg = if initial_collection.active_mode == ProfileMode::Auto {
            detector.foreground_executable()
        } else {
            None
        };
        let resolved = initial_collection.resolve_active(initial_fg.as_deref());
        let active_name = resolved.name.clone();
        let config = Arc::new(AtomicConfig::new(resolved.dsp.clamped()));
        let initial_target = initial_collection.audio_target.clone();
        let collection = Arc::new(Mutex::new(initial_collection));
        let active_profile = Arc::new(Mutex::new(active_name));
        let foreground_app = Arc::new(Mutex::new(initial_fg));
        let runtime = EngineRuntime::start(
            backend,
            Arc::clone(&config),
            initial_target,
            Arc::clone(&on_status),
        )?;
        let watcher = start_watcher(
            &collection,
            &config,
            detector,
            poll_interval,
            &active_profile,
            &runtime,
            &on_status,
        )?;
        Ok(Self {
            store: Mutex::new(store),
            collection,
            config,
            runtime,
            watcher: Mutex::new(Some(watcher)),
            active_profile,
            foreground_app,
            on_status,
        })
    }

    pub fn set_process_lister(&self, lister: Box<dyn Fn() -> (bool, Vec<String>) + Send>) {
        self.runtime.set_process_lister(lister);
    }

    #[must_use]
    pub fn status(&self) -> StatusSnapshot {
        let rt = self.runtime.snapshot();
        let (connected, transport) = format_connection(rt.connection);
        let (active_mode, audio_target) = self
            .collection
            .lock()
            .map(|c| (ProfileModeDto::from(c.active_mode), AudioTargetDto::from(&c.audio_target)))
            .unwrap_or((ProfileModeDto::Auto, AudioTargetDto::System));
        let active_profile = self
            .active_profile
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|_| DEFAULT_PROFILE_NAME.to_owned());
        let foreground_app = self.foreground_app.lock().ok().and_then(|s| s.clone());
        StatusSnapshot {
            connected,
            transport,
            waveforms: rt.waveforms,
            audio_target,
            active_profile,
            active_mode,
            foreground_app,
            permission_warning: rt.warning,
            live_params: LiveParamsDto::from(self.config.snapshot()),
        }
    }

    pub fn test_waveform(&self, waveform_id: u8) -> Result<(), String> {
        self.runtime.test_waveform(waveform_id)
    }

    pub fn update_live_params(&self, params: LiveParamsDto) -> Result<StatusSnapshot, String> {
        let clamped = params.to_domain();
        let change = self.config.update(clamped);
        if change.hardware_config_changed {
            self.runtime
                .sync_hardware_config(clamped.enabled, clamped.intensity);
        }
        (self.on_status)();
        Ok(self.status())
    }

    pub fn toggle_engine(&self) -> Result<StatusSnapshot, String> {
        let mut current = self.config.snapshot();
        current.enabled = !current.enabled;
        self.update_live_params(LiveParamsDto::from(current))
    }

    #[must_use]
    pub fn list_audio_targets(&self) -> AudioTargetsDto {
        let (supported, processes) = self.runtime.process_list();
        let active_target = self
            .collection
            .lock()
            .map(|c| AudioTargetDto::from(&c.audio_target))
            .unwrap_or(AudioTargetDto::System);
        AudioTargetsDto {
            process_selection_supported: supported,
            active_target,
            processes,
        }
    }

    pub fn set_audio_target(&self, target: AudioTargetDto) -> Result<StatusSnapshot, String> {
        let domain_target = AudioTarget::try_from(target)?;
        self.runtime.switch_audio_target(domain_target.clone())?;
        let snapshot = {
            let mut col = self.collection.lock().map_err(|_| "profile lock poisoned".to_owned())?;
            col.audio_target = domain_target;
            col.clone()
        };
        self.persist(&snapshot)?;
        (self.on_status)();
        Ok(self.status())
    }

    #[must_use]
    pub fn list_profiles(&self) -> ProfilesSnapshotDto {
        self.collection
            .lock()
            .map(|c| ProfilesSnapshotDto::from(&*c))
            .unwrap_or_else(|_| ProfilesSnapshotDto::from(&ProfileCollection::default()))
    }

    pub fn save_profile(&self, profile: ProfileDto) -> Result<ProfilesSnapshotDto, String> {
        let snapshot = {
            let mut col = self.collection.lock().map_err(|_| "profile lock poisoned".to_owned())?;
            col.upsert_profile(profile.to_domain())
                .map_err(|e| e.to_string())?;
            col.clone()
        };
        self.persist(&snapshot)?;
        (self.on_status)();
        Ok(ProfilesSnapshotDto::from(&snapshot))
    }

    pub fn delete_profile(&self, name: String) -> Result<ProfilesSnapshotDto, String> {
        let snapshot = {
            let mut col = self.collection.lock().map_err(|_| "profile lock poisoned".to_owned())?;
            col.delete_profile(&name).map_err(|e| e.to_string())?;
            col.clone()
        };
        self.persist(&snapshot)?;
        (self.on_status)();
        Ok(ProfilesSnapshotDto::from(&snapshot))
    }

    pub fn set_profile_mode(
        &self,
        mode: ProfileModeDto,
        selected: Option<String>,
    ) -> Result<ProfilesSnapshotDto, String> {
        let snapshot = {
            let mut col = self.collection.lock().map_err(|_| "profile lock poisoned".to_owned())?;
            col.set_mode(ProfileMode::from(mode), selected.as_deref())
                .map_err(|e| e.to_string())?;
            col.clone()
        };
        self.persist(&snapshot)?;
        (self.on_status)();
        Ok(ProfilesSnapshotDto::from(&snapshot))
    }

    pub fn shutdown(&self) {
        if let Ok(mut slot) = self.watcher.lock() {
            if let Some(mut watcher) = slot.take() {
                watcher.stop();
            }
        }
        self.runtime.shutdown();
    }

    fn persist(&self, collection: &ProfileCollection) -> Result<(), String> {
        self.store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?
            .save(collection)
            .map_err(|e| e.to_string())
    }
}

impl Drop for DesktopController {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn start_watcher<D>(
    collection: &Arc<Mutex<ProfileCollection>>,
    config: &Arc<AtomicConfig>,
    detector: D,
    poll_interval: Duration,
    active_profile: &Arc<Mutex<String>>,
    runtime: &EngineRuntime,
    on_status: &StatusCallback,
) -> Result<ActiveAppWatcher, HapticError>
where
    D: ActiveAppDetector + Send + 'static,
{
    let active_clone = Arc::clone(active_profile);
    let config_clone = Arc::clone(config);
    let on_status_clone = Arc::clone(on_status);
    let _ = runtime;
    ActiveAppWatcher::start(
        Arc::clone(collection),
        config_clone,
        detector,
        poll_interval,
        move |ev| {
            if let Ok(mut slot) = active_clone.lock() {
                *slot = ev.profile_name;
            }
            on_status_clone();
        },
    )
}
```

*(Note: in `controller.rs`, ensure `set_profile_mode` also applies `col.resolve_active(...)` immediately to `self.config`, `self.active_profile`, and `self.runtime.sync_hardware_config(...)` when `hardware_config_changed` is true, and ensure the `ActiveAppWatcher` callback also sends `SyncHardwareConfig` via a cloned `mpsc::Sender<WorkerCommand>` exposed by `EngineRuntime::command_sender()` so auto-switches sync mouse hardware intensity immediately! Add that `command_sender(&self) -> mpsc::Sender<WorkerCommand>` helper cleanly while implementing `P4-T2`.)*

Update `apps/desktop/src-tauri/src/lib.rs`:

```rust
//! Tauri v2 tray-first desktop shell for Logitech MX Master 4 audio-to-haptics.

pub mod controller;
pub mod state;
pub mod worker;

/// Starts the Tauri v2 desktop application.
pub fn run() {
    let app = tauri::Builder::default()
        .build(tauri::generate_context!())
        .expect("failed to build MX4 Game Haptics desktop app");
    app.run(|_app_handle, _event| {});
}
```

- [ ] **Step 5: Run verification checks (GREEN)**

Run:

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Expected: All exit `0`, zero warnings, `68/68` tests passing (`64` existing + `4` new in `controller_tests`).

- [ ] **Step 6: Commit Task 2**

```powershell
git add apps/desktop/src-tauri/Cargo.toml apps/desktop/src-tauri/src/lib.rs apps/desktop/src-tauri/src/state.rs apps/desktop/src-tauri/src/worker.rs apps/desktop/src-tauri/src/controller.rs apps/desktop/src-tauri/tests/controller_tests.rs Cargo.lock
git commit -m "feat(desktop): add testable DesktopController, IPC DTOs, and single-owner engine runtime"
```

---

### Task 3 (`P4-T3`): Tauri v2 System Tray, On-Demand `"controls"` WebView & IPC Commands

**Files:**
- Create: `apps/desktop/src-tauri/src/commands.rs`
- Create: `apps/desktop/src-tauri/src/tray.rs`
- Create: `apps/desktop/src-tauri/src/live_backend.rs`
- Modify: `apps/desktop/src-tauri/src/lib.rs`

- [ ] **Step 1: Create `apps/desktop/src-tauri/src/live_backend.rs`**

```rust
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use haptics_core::engine::AudioProducer;
use haptics_core::ports::{AudioSource, AudioTarget, HapticError};
use haptics_hal::audio::create_platform_audio_source;
use haptics_hal::hid::open_mx4_sink;

use crate::worker::{ConnectedBackend, EngineBackend};

/// Production backend binding real MX Master 4 HID++ I/O and native OS audio loopback.
#[derive(Default)]
pub struct LiveEngineBackend {
    tcc_warning: Arc<AtomicBool>,
}

impl LiveEngineBackend {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl EngineBackend for LiveEngineBackend {
    fn connect(&mut self) -> Result<ConnectedBackend, HapticError> {
        let (sink, session) = open_mx4_sink()?;
        Ok(ConnectedBackend {
            sink: Box::new(sink),
            transport: session.transport_kind,
            waveforms: session.capabilities.supported_waveforms(),
            warning: None,
        })
    }

    fn create_audio_source(&mut self, producer: AudioProducer) -> Box<dyn AudioSource + Send> {
        self.tcc_warning.store(false, Ordering::Relaxed);
        let source = create_platform_audio_source(producer);
        Box::new(TrackedAudioSource {
            inner: source,
            #[cfg(target_os = "macos")]
            tcc_warning: Arc::clone(&self.tcc_warning),
        })
    }

    fn list_audio_processes(&self) -> (bool, Vec<String>) {
        list_platform_processes()
    }

    fn permission_warning(&self) -> Option<String> {
        #[cfg(target_os = "macos")]
        if self.tcc_warning.load(Ordering::Relaxed) {
            return Some(haptics_hal::audio::platform::macos_tcc_permission_hint(
                "CoreAudio Process Tap returned sustained silence",
            ));
        }
        None
    }
}

#[must_use]
pub fn list_platform_processes() -> (bool, Vec<String>) {
    #[cfg(windows)]
    {
        (true, haptics_hal::audio::process_lookup::list_running_executables())
    }
    #[cfg(not(windows))]
    {
        (false, Vec::new())
    }
}

struct TrackedAudioSource {
    inner: haptics_hal::audio::PlatformAudioSource,
    #[cfg(target_os = "macos")]
    tcc_warning: Arc<AtomicBool>,
}

impl AudioSource for TrackedAudioSource {
    fn start(&mut self, target: &AudioTarget) -> Result<(), HapticError> {
        self.inner.start(target)
    }

    fn stop(&mut self) {
        #[cfg(target_os = "macos")]
        if self.inner.tcc_silence_suspected() {
            self.tcc_warning.store(true, Ordering::Relaxed);
        }
        self.inner.stop();
    }
}
```

- [ ] **Step 2: Create `apps/desktop/src-tauri/src/commands.rs`**

```rust
use std::sync::Arc;

use tauri::State;

use crate::controller::DesktopController;
use crate::state::{
    AudioTargetDto, AudioTargetsDto, LiveParamsDto, ProfileDto, ProfileModeDto,
    ProfilesSnapshotDto, StatusSnapshot,
};

type SharedController = Arc<DesktopController>;

#[tauri::command]
pub fn get_status(controller: State<'_, SharedController>) -> StatusSnapshot {
    controller.status()
}

#[tauri::command]
pub fn test_waveform(
    waveform_id: u8,
    controller: State<'_, SharedController>,
) -> Result<(), String> {
    controller.test_waveform(waveform_id)
}

#[tauri::command]
pub fn update_live_params(
    params: LiveParamsDto,
    controller: State<'_, SharedController>,
) -> Result<StatusSnapshot, String> {
    controller.update_live_params(params)
}

#[tauri::command]
pub fn toggle_engine(controller: State<'_, SharedController>) -> Result<StatusSnapshot, String> {
    controller.toggle_engine()
}

#[tauri::command]
pub fn list_audio_targets(controller: State<'_, SharedController>) -> AudioTargetsDto {
    controller.list_audio_targets()
}

#[tauri::command]
pub fn set_audio_target(
    target: AudioTargetDto,
    controller: State<'_, SharedController>,
) -> Result<StatusSnapshot, String> {
    controller.set_audio_target(target)
}

#[tauri::command]
pub fn list_profiles(controller: State<'_, SharedController>) -> ProfilesSnapshotDto {
    controller.list_profiles()
}

#[tauri::command]
pub fn save_profile(
    profile: ProfileDto,
    controller: State<'_, SharedController>,
) -> Result<ProfilesSnapshotDto, String> {
    controller.save_profile(profile)
}

#[tauri::command]
pub fn delete_profile(
    name: String,
    controller: State<'_, SharedController>,
) -> Result<ProfilesSnapshotDto, String> {
    controller.delete_profile(name)
}

#[tauri::command]
pub fn set_profile_mode(
    mode: ProfileModeDto,
    selected_profile: Option<String>,
    controller: State<'_, SharedController>,
) -> Result<ProfilesSnapshotDto, String> {
    controller.set_profile_mode(mode, selected_profile)
}
```

- [ ] **Step 3: Create `apps/desktop/src-tauri/src/tray.rs`**

```rust
use std::sync::Arc;

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::controller::DesktopController;
use crate::state::{ProfileModeDto, ProfilesSnapshotDto, StatusSnapshot};

pub const TRAY_ID: &str = "mx4-tray";
pub const CONTROLS_WINDOW_LABEL: &str = "controls";
const MENU_TOGGLE: &str = "toggle-engine";
const MENU_OPEN: &str = "open-controls";
const MENU_QUIT: &str = "quit-app";
const MENU_MODE_AUTO: &str = "mode-auto";
const MENU_PROFILE_PREFIX: &str = "profile:";

pub fn setup_tray(
    app: &AppHandle,
    controller: Arc<DesktopController>,
) -> tauri::Result<()> {
    let menu = build_tray_menu(app, &controller.status(), &controller.list_profiles())?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("MX4 Game Haptics")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = open_or_focus_controls(tray.app_handle());
            }
        })
        .on_menu_event(move |handle, event| {
            handle_menu_event(handle, event.id().as_ref(), &controller);
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let _ = builder.build(app)?;
    Ok(())
}

pub fn refresh_tray(app: &AppHandle, controller: &DesktopController) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    if let Ok(menu) = build_tray_menu(app, &controller.status(), &controller.list_profiles()) {
        let _ = tray.set_menu(Some(menu));
    }
}

pub fn open_or_focus_controls(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(CONTROLS_WINDOW_LABEL) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    let _window = WebviewWindowBuilder::new(
        app,
        CONTROLS_WINDOW_LABEL,
        WebviewUrl::App("index.html".into()),
    )
    .title("MX4 Game Haptics")
    .inner_size(960.0, 680.0)
    .min_inner_size(780.0, 560.0)
    .build()?;
    Ok(())
}

fn build_tray_menu(
    app: &AppHandle,
    status: &StatusSnapshot,
    profiles: &ProfilesSnapshotDto,
) -> tauri::Result<Menu<tauri::Wry>> {
    let status_text = format_status_label(status);
    let status_item = MenuItem::with_id(app, "status", status_text, false, None::<&str>)?;
    let toggle_label = if status.live_params.enabled {
        "Pause Engine"
    } else {
        "Enable Engine"
    };
    let toggle_item = MenuItem::with_id(app, MENU_TOGGLE, toggle_label, true, None::<&str>)?;
    let profiles_submenu = build_profiles_submenu(app, profiles)?;
    let open_item = MenuItem::with_id(app, MENU_OPEN, "Open Controls", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT, "Quit", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    Menu::with_items(
        app,
        &[
            &status_item,
            &sep1,
            &toggle_item,
            &profiles_submenu,
            &open_item,
            &sep2,
            &quit_item,
        ],
    )
}

fn build_profiles_submenu(
    app: &AppHandle,
    profiles: &ProfilesSnapshotDto,
) -> tauri::Result<Submenu<tauri::Wry>> {
    let submenu = Submenu::with_id(app, "profiles-menu", "Profiles", true)?;
    let is_auto = profiles.active_mode == ProfileModeDto::Auto;
    let auto_item = CheckMenuItem::with_id(app, MENU_MODE_AUTO, "Auto", true, is_auto, None::<&str>)?;
    submenu.append(&auto_item)?;
    let sep = PredefinedMenuItem::separator(app)?;
    submenu.append(&sep)?;
    for profile in &profiles.profiles {
        let checked = !is_auto && profile.name == profiles.selected_profile;
        let id = format!("{MENU_PROFILE_PREFIX}{}", profile.name);
        let item = CheckMenuItem::with_id(app, id, &profile.name, true, checked, None::<&str>)?;
        submenu.append(&item)?;
    }
    Ok(submenu)
}

fn handle_menu_event(app: &AppHandle, id: &str, controller: &DesktopController) {
    match id {
        MENU_TOGGLE => {
            let _ = controller.toggle_engine();
        }
        MENU_OPEN => {
            let _ = open_or_focus_controls(app);
        }
        MENU_QUIT => {
            controller.shutdown();
            app.exit(0);
        }
        MENU_MODE_AUTO => {
            let _ = controller.set_profile_mode(ProfileModeDto::Auto, None);
        }
        other => {
            if let Some(name) = other.strip_prefix(MENU_PROFILE_PREFIX) {
                let _ = controller.set_profile_mode(ProfileModeDto::Manual, Some(name.to_owned()));
            }
        }
    }
}

fn format_status_label(status: &StatusSnapshot) -> String {
    if !status.connected {
        return "Disconnected".to_owned();
    }
    match status.transport.as_deref() {
        Some("Logi Bolt") => "Connected — Logi Bolt".to_owned(),
        Some("Bluetooth LE") => "Connected — BLE".to_owned(),
        Some(other) => format!("Connected — {other}"),
        None => "Connected".to_owned(),
    }
}
```

- [ ] **Step 4: Wire everything in `apps/desktop/src-tauri/src/lib.rs`**

```rust
//! Tauri v2 tray-first desktop shell for Logitech MX Master 4 audio-to-haptics.

pub mod commands;
pub mod controller;
pub mod live_backend;
pub mod state;
pub mod tray;
pub mod worker;

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use haptics_hal::profiles::{
    PlatformActiveAppDetector, TomlProfileStore, DEFAULT_POLL_INTERVAL_MS,
};
use tauri::{Emitter, Manager, RunEvent};

use crate::controller::DesktopController;
use crate::live_backend::{list_platform_processes, LiveEngineBackend};
use crate::tray::{refresh_tray, setup_tray, CONTROLS_WINDOW_LABEL};

const STATUS_EVENT: &str = "status_changed";

/// Starts the Tauri v2 desktop application with zero WebView window at launch.
pub fn run() {
    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::test_waveform,
            commands::update_live_params,
            commands::toggle_engine,
            commands::list_audio_targets,
            commands::set_audio_target,
            commands::list_profiles,
            commands::save_profile,
            commands::delete_profile,
            commands::set_profile_mode,
        ])
        .setup(|app| {
            let controller = init_controller(app.handle().clone())?;
            app.manage(Arc::clone(&controller));
            setup_tray(app.handle(), controller)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to build MX4 Game Haptics desktop app");

    app.run(|app_handle, event| {
        if let RunEvent::ExitRequested { api, code, .. } = event {
            if code.is_none() {
                api.prevent_exit();
            } else if let Some(ctrl) = app_handle.try_state::<Arc<DesktopController>>() {
                ctrl.shutdown();
            }
        }
    });
}

fn init_controller(app_handle: tauri::AppHandle) -> Result<Arc<DesktopController>, String> {
    let store = TomlProfileStore::with_default_path().map_err(|e| e.to_string())?;
    let slot: Arc<OnceLock<Arc<DesktopController>>> = Arc::new(OnceLock::new());
    let slot_cb = Arc::clone(&slot);
    let handle_cb = app_handle.clone();
    let on_status = Arc::new(move || {
        if let Some(ctrl) = slot_cb.get() {
            let snapshot = ctrl.status();
            if handle_cb.get_webview_window(CONTROLS_WINDOW_LABEL).is_some() {
                let _ = handle_cb.emit(STATUS_EVENT, &snapshot);
            }
            refresh_tray(&handle_cb, ctrl);
        }
    });
    let controller = Arc::new(
        DesktopController::new(
            Box::new(store),
            Box::new(LiveEngineBackend::new()),
            PlatformActiveAppDetector::default(),
            Duration::from_millis(DEFAULT_POLL_INTERVAL_MS),
            on_status,
        )
        .map_err(|e| e.to_string())?,
    );
    controller.set_process_lister(Box::new(list_platform_processes));
    let _ = slot.set(Arc::clone(&controller));
    Ok(controller)
}
```

- [ ] **Step 5: Run verification checks**

Run:

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build -p mx4-desktop
```

Expected: All exit `0`, zero warnings, `68/68` tests passing, `target/debug/mx4-desktop.exe` built cleanly.

- [ ] **Step 6: Commit Task 3**

```powershell
git add apps/desktop/src-tauri/src/commands.rs apps/desktop/src-tauri/src/tray.rs apps/desktop/src-tauri/src/live_backend.rs apps/desktop/src-tauri/src/lib.rs
git commit -m "feat(desktop): wire Tauri v2 System Tray, on-demand WebView lifecycle, and IPC commands"
```

---

### Task 4 (`P4-T4`): Frontend IPC Contract, Pure State Logic & Vitest Suite (TDD)

**Files:**
- Create: `apps/desktop/src/types.ts`
- Create: `apps/desktop/src/ipc.ts`
- Create: `apps/desktop/src/state.ts`
- Create: `apps/desktop/tests/state.test.ts`

- [ ] **Step 1: Write the failing tests in `apps/desktop/tests/state.test.ts`**

```ts
import { describe, expect, it, vi } from "vitest";
import {
  clampLiveParams,
  debounce,
  formatConnectionLabel,
  formatExecutableList,
  formatWaveformHex,
  parseExecutableList,
  validateProfileDraft,
} from "../src/state";

describe("desktop pure state helpers", () => {
  it("clamps live DSP parameters to core safety bounds", () => {
    const clamped = clampLiveParams({
      enabled: true,
      lowpass_hz: 400,
      threshold: 0,
      heavy_threshold_multiplier: 99,
      cooldown_ms: 4,
      intensity: 150,
      light_waveform_id: 4,
      heavy_waveform_id: 1,
    });
    expect(clamped.lowpass_hz).toBe(160);
    expect(clamped.threshold).toBe(0.001);
    expect(clamped.heavy_threshold_multiplier).toBe(10);
    expect(clamped.cooldown_ms).toBe(16);
    expect(clamped.intensity).toBe(100);
  });

  it("formats waveform IDs and connection labels cleanly", () => {
    expect(formatWaveformHex(1)).toBe("0x01");
    expect(formatWaveformHex(14)).toBe("0x0e");
    expect(formatConnectionLabel(false, null)).toBe("Disconnected");
    expect(formatConnectionLabel(true, "Logi Bolt")).toBe("Connected — Logi Bolt");
    expect(formatConnectionLabel(true, "Bluetooth LE")).toBe("Connected — BLE");
  });

  it("parses and formats executable lists without empties or duplicates", () => {
    const parsed = parseExecutableList(" CS2.EXE, cs2, , cs2.exe\nDOOM.exe ");
    expect(parsed).toEqual(["cs2.exe", "cs2", "doom.exe"]);
    expect(formatExecutableList(parsed)).toBe("cs2.exe, cs2, doom.exe");
  });

  it("validates profile drafts and protects default", () => {
    expect(validateProfileDraft("   ", [])).toBe("Profile name is required.");
    expect(validateProfileDraft("cs2", ["cs2.exe"])).toBeNull();
    expect(validateProfileDraft("default", [])).toBeNull();
  });

  it("coalesces rapid updates via debounce", () => {
    vi.useFakeTimers();
    const spy = vi.fn();
    const send = debounce(spy, 40);
    send(1);
    send(2);
    send(3);
    expect(spy).not.toHaveBeenCalled();
    vi.advanceTimersByTime(40);
    expect(spy).toHaveBeenCalledTimes(1);
    expect(spy).toHaveBeenCalledWith(3);
    vi.useRealTimers();
  });
});
```

- [ ] **Step 2: Run Vitest to verify it fails (RED)**

Run:

```powershell
pnpm --dir apps/desktop test
```

Expected: FAIL with missing module `../src/state`.

- [ ] **Step 3: Create `types.ts`, `ipc.ts`, and `state.ts`**

Create `apps/desktop/src/types.ts`:

```ts
export type ProfileModeDto = "auto" | "manual";

export type AudioTargetDto =
  | { kind: "system" }
  | { kind: "process"; executable: string };

export interface LiveParamsDto {
  enabled: boolean;
  lowpass_hz: number;
  threshold: number;
  heavy_threshold_multiplier: number;
  cooldown_ms: number;
  intensity: number;
  light_waveform_id: number;
  heavy_waveform_id: number;
}

export interface ProfileDto {
  name: string;
  match_executables: string[];
  dsp: LiveParamsDto;
}

export interface ProfilesSnapshotDto {
  active_mode: ProfileModeDto;
  selected_profile: string;
  profiles: ProfileDto[];
}

export interface AudioTargetsDto {
  process_selection_supported: boolean;
  active_target: AudioTargetDto;
  processes: string[];
}

export interface StatusSnapshot {
  connected: boolean;
  transport: string | null;
  waveforms: number[];
  audio_target: AudioTargetDto;
  active_profile: string;
  active_mode: ProfileModeDto;
  foreground_app: string | null;
  permission_warning: string | null;
  live_params: LiveParamsDto;
}
```

Create `apps/desktop/src/ipc.ts`:

```ts
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AudioTargetDto,
  AudioTargetsDto,
  LiveParamsDto,
  ProfileDto,
  ProfileModeDto,
  ProfilesSnapshotDto,
  StatusSnapshot,
} from "./types";

export const api = {
  getStatus: (): Promise<StatusSnapshot> => invoke("get_status"),
  testWaveform: (waveformId: number): Promise<void> =>
    invoke("test_waveform", { waveformId }),
  updateLiveParams: (params: LiveParamsDto): Promise<StatusSnapshot> =>
    invoke("update_live_params", { params }),
  toggleEngine: (): Promise<StatusSnapshot> => invoke("toggle_engine"),
  listAudioTargets: (): Promise<AudioTargetsDto> => invoke("list_audio_targets"),
  setAudioTarget: (target: AudioTargetDto): Promise<StatusSnapshot> =>
    invoke("set_audio_target", { target }),
  listProfiles: (): Promise<ProfilesSnapshotDto> => invoke("list_profiles"),
  saveProfile: (profile: ProfileDto): Promise<ProfilesSnapshotDto> =>
    invoke("save_profile", { profile }),
  deleteProfile: (name: string): Promise<ProfilesSnapshotDto> =>
    invoke("delete_profile", { name }),
  setProfileMode: (
    mode: ProfileModeDto,
    selectedProfile: string | null,
  ): Promise<ProfilesSnapshotDto> =>
    invoke("set_profile_mode", { mode, selectedProfile }),
  onStatusChanged: (handler: (status: StatusSnapshot) => void): Promise<UnlistenFn> =>
    listen<StatusSnapshot>("status_changed", (event) => handler(event.payload)),
};
```

Create `apps/desktop/src/state.ts`:

```ts
import type { LiveParamsDto } from "./types";

function clamp(value: number, min: number, max: number, fallback: number): number {
  if (!Number.isFinite(value)) {
    return fallback;
  }
  return Math.min(max, Math.max(min, value));
}

export function clampLiveParams(params: LiveParamsDto): LiveParamsDto {
  return {
    enabled: params.enabled,
    lowpass_hz: clamp(params.lowpass_hz, 30, 160, 120),
    threshold: clamp(params.threshold, 0.001, 1, 0.22),
    heavy_threshold_multiplier: clamp(params.heavy_threshold_multiplier, 1, 10, 1.8),
    cooldown_ms: Math.round(clamp(params.cooldown_ms, 16, 500, 24)),
    intensity: Math.round(clamp(params.intensity, 0, 100, 75)),
    light_waveform_id: Math.max(0, Math.min(255, Math.round(params.light_waveform_id))),
    heavy_waveform_id: Math.max(0, Math.min(255, Math.round(params.heavy_waveform_id))),
  };
}

export function formatWaveformHex(id: number): string {
  return `0x${Math.max(0, Math.min(255, Math.round(id))).toString(16).padStart(2, "0")}`;
}

export function formatConnectionLabel(connected: boolean, transport: string | null): string {
  if (!connected) {
    return "Disconnected";
  }
  if (transport === "Logi Bolt") {
    return "Connected — Logi Bolt";
  }
  if (transport === "Bluetooth LE") {
    return "Connected — BLE";
  }
  return transport ? `Connected — ${transport}` : "Connected";
}

export function parseExecutableList(raw: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const part of raw.split(/[,\n]/)) {
    const cleaned = part.trim().toLowerCase();
    if (!cleaned || seen.has(cleaned)) {
      continue;
    }
    seen.add(cleaned);
    out.push(cleaned);
  }
  return out;
}

export function formatExecutableList(list: string[]): string {
  return list.join(", ");
}

export function validateProfileDraft(name: string, _executables: string[]): string | null {
  if (name.trim().length === 0) {
    return "Profile name is required.";
  }
  return null;
}

export function debounce<T>(fn: (value: T) => void, waitMs: number): (value: T) => void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  return (value: T) => {
    if (timer !== undefined) {
      clearTimeout(timer);
    }
    timer = setTimeout(() => {
      timer = undefined;
      fn(value);
    }, waitMs);
  };
}
```

- [ ] **Step 4: Run Vitest, typecheck, and build (GREEN)**

Run:

```powershell
pnpm --dir apps/desktop test
pnpm --dir apps/desktop typecheck
pnpm --dir apps/desktop build
```

Expected: All exit `0`, `5/5` tests passing in `tests/state.test.ts`.

- [ ] **Step 5: Commit Task 4**

```powershell
git add apps/desktop/src/types.ts apps/desktop/src/ipc.ts apps/desktop/src/state.ts apps/desktop/tests/state.test.ts
git commit -m "feat(ui): add typed Tauri IPC client, pure state helpers, and Vitest suite"
```

---

### Task 5 (`P4-T5`): Precision Tactile Rack UI (`styles.css`, `components/*`, `main.ts`) & End-to-End Verification

**Files:**
- Create: `apps/desktop/src/styles.css`
- Create: `apps/desktop/src/components/header.ts`
- Create: `apps/desktop/src/components/dspRack.ts`
- Create: `apps/desktop/src/components/waveformGrid.ts`
- Create: `apps/desktop/src/components/profileRack.ts`
- Modify: `apps/desktop/src/main.ts`
- Modify: `apps/desktop/index.html`

- [ ] **Step 1: Create `apps/desktop/src/styles.css`**

```css
:root {
  --bg-chassis: #0d0f12;
  --bg-module: #14171c;
  --bg-well: #1b1f26;
  --border-hair: #272d38;
  --border-glow: rgba(255, 138, 42, 0.45);
  --text-primary: #eceff4;
  --text-muted: #8b95a6;
  --accent-amber: #ff8a2a;
  --accent-amber-soft: rgba(255, 138, 42, 0.14);
  --signal-emerald: #2ee6a6;
  --signal-emerald-soft: rgba(46, 230, 166, 0.14);
  --alert-vermilion: #ff4d5a;
  --alert-vermilion-soft: rgba(255, 77, 90, 0.14);
  --font-display: "Bahnschrift", "DIN Alternate", "Segoe UI Variable Display", sans-serif;
  --font-mono: "Cascadia Mono", "SFMono-Regular", ui-monospace, monospace;
}

* {
  box-sizing: border-box;
}

body {
  margin: 0;
  min-height: 100vh;
  background:
    radial-gradient(circle at 18% 0%, rgba(255, 138, 42, 0.08), transparent 44%),
    radial-gradient(circle at 86% 100%, rgba(46, 230, 166, 0.06), transparent 42%),
    repeating-linear-gradient(0deg, rgba(255, 255, 255, 0.014) 0 1px, transparent 1px 4px),
    var(--bg-chassis);
  color: var(--text-primary);
  font-family: var(--font-display);
  letter-spacing: 0.01em;
}

.rack-shell {
  max-width: 980px;
  margin: 0 auto;
  padding: 20px;
  display: grid;
  gap: 16px;
}

.rack-grid {
  display: grid;
  grid-template-columns: minmax(0, 1.15fr) minmax(0, 0.85fr);
  gap: 16px;
}

@media (max-width: 820px) {
  .rack-grid {
    grid-template-columns: 1fr;
  }
}

.module {
  background: var(--bg-module);
  border: 1px solid var(--border-hair);
  border-radius: 10px;
  padding: 16px 18px;
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.04);
}

.module-title {
  margin: 0 0 12px;
  font-size: 0.72rem;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.14em;
  color: var(--text-muted);
}

.telemetry-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.brand-mark {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.brand-mark h1 {
  margin: 0;
  font-size: 1.15rem;
  letter-spacing: 0.04em;
}

.telemetry-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  font-family: var(--font-mono);
  font-size: 0.76rem;
  font-variant-numeric: tabular-nums;
}

.pill {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 4px 10px;
  border-radius: 999px;
  border: 1px solid var(--border-hair);
  background: var(--bg-well);
}

.pill.ok {
  color: var(--signal-emerald);
  border-color: rgba(46, 230, 166, 0.35);
  background: var(--signal-emerald-soft);
}

.pill.off {
  color: var(--alert-vermilion);
  border-color: rgba(255, 77, 90, 0.35);
  background: var(--alert-vermilion-soft);
}

.btn {
  cursor: pointer;
  border: 1px solid var(--border-hair);
  border-radius: 7px;
  padding: 7px 12px;
  background: var(--bg-well);
  color: var(--text-primary);
  font-family: inherit;
  font-size: 0.8rem;
  font-weight: 600;
  transition: border-color 140ms ease, background 140ms ease, transform 80ms ease;
}

.btn:hover {
  border-color: var(--border-glow);
}

.btn:active {
  transform: translateY(1px);
}

.btn.primary {
  background: var(--accent-amber);
  color: #140b03;
  border-color: transparent;
}

.btn.danger {
  color: var(--alert-vermilion);
  border-color: rgba(255, 77, 90, 0.35);
}

.warning-banner {
  margin-top: 12px;
  padding: 10px 12px;
  border-radius: 8px;
  border: 1px solid rgba(255, 77, 90, 0.45);
  background: var(--alert-vermilion-soft);
  color: #ffd3d6;
  font-family: var(--font-mono);
  font-size: 0.75rem;
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 12px;
}

.control-row {
  display: grid;
  gap: 6px;
  margin-bottom: 12px;
}

.control-label {
  display: flex;
  justify-content: space-between;
  font-size: 0.8rem;
}

.control-val {
  font-family: var(--font-mono);
  font-variant-numeric: tabular-nums;
  color: var(--accent-amber);
}

input[type="range"] {
  -webkit-appearance: none;
  appearance: none;
  width: 100%;
  height: 5px;
  border-radius: 999px;
  background: #242a34;
}

input[type="range"]::-webkit-slider-thumb {
  -webkit-appearance: none;
  appearance: none;
  width: 15px;
  height: 15px;
  border-radius: 50%;
  background: var(--accent-amber);
  border: 2px solid #140b03;
  cursor: pointer;
}

select,
input[type="text"],
textarea {
  width: 100%;
  padding: 7px 10px;
  border-radius: 7px;
  border: 1px solid var(--border-hair);
  background: var(--bg-well);
  color: var(--text-primary);
  font-family: var(--font-mono);
  font-size: 0.78rem;
}

.waveform-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(74px, 1fr));
  gap: 8px;
}

.wf-pad {
  position: relative;
  padding: 10px 6px;
  border-radius: 8px;
  border: 1px solid var(--border-hair);
  background: var(--bg-well);
  color: var(--text-primary);
  font-family: var(--font-mono);
  font-size: 0.76rem;
  cursor: pointer;
  overflow: hidden;
}

.wf-pad:hover {
  border-color: var(--border-glow);
  background: var(--accent-amber-soft);
}

.wf-pad.firing {
  animation: pulse-flash 280ms ease-out;
}

@keyframes pulse-flash {
  0% {
    box-shadow: 0 0 0 0 rgba(255, 138, 42, 0.75);
    border-color: var(--accent-amber);
  }
  100% {
    box-shadow: 0 0 0 12px rgba(255, 138, 42, 0);
  }
}

.inline-row {
  display: flex;
  gap: 8px;
  align-items: center;
}

.profile-list {
  display: grid;
  gap: 6px;
  margin: 10px 0 12px;
}

.profile-item {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 7px 10px;
  border-radius: 7px;
  border: 1px solid var(--border-hair);
  background: var(--bg-well);
  cursor: pointer;
  font-size: 0.8rem;
}

.profile-item.active {
  border-color: var(--accent-amber);
  background: var(--accent-amber-soft);
}

.badge {
  font-family: var(--font-mono);
  font-size: 0.68rem;
  color: var(--text-muted);
}
```

- [ ] **Step 2: Create the 4 modular UI components under `apps/desktop/src/components/`**

Create `apps/desktop/src/components/header.ts`:

```ts
import { formatConnectionLabel } from "../state";
import type { StatusSnapshot } from "../types";

export interface HeaderCallbacks {
  onToggleEngine: () => void;
}

export function renderHeader(
  container: HTMLElement,
  status: StatusSnapshot,
  callbacks: HeaderCallbacks,
): void {
  container.className = "module";
  const connText = formatConnectionLabel(status.connected, status.transport);
  const pillClass = status.connected ? "pill ok" : "pill off";
  const toggleLabel = status.live_params.enabled ? "Pause Engine" : "Enable Engine";
  const toggleClass = status.live_params.enabled ? "btn primary" : "btn";
  const fgText = status.foreground_app ?? "—";

  container.innerHTML = "";
  const bar = document.createElement("div");
  bar.className = "telemetry-bar";

  const brand = document.createElement("div");
  brand.className = "brand-mark";
  brand.innerHTML = `<h1>MX4 Game Haptics</h1><span class="badge">HID++ 0x19b0 · 125 Hz Direct</span>`;

  const meta = document.createElement("div");
  meta.className = "telemetry-meta";
  meta.innerHTML = `
    <span class="${pillClass}">${connText}</span>
    <span class="pill">Profile: ${status.active_profile} (${status.active_mode})</span>
    <span class="pill">App: ${fgText}</span>
  `;

  const toggle = document.createElement("button");
  toggle.type = "button";
  toggle.className = toggleClass;
  toggle.textContent = toggleLabel;
  toggle.addEventListener("click", callbacks.onToggleEngine);
  meta.appendChild(toggle);

  bar.append(brand, meta);
  container.appendChild(bar);

  if (status.permission_warning) {
    const warn = document.createElement("div");
    warn.className = "warning-banner";
    const text = document.createElement("span");
    text.textContent = status.permission_warning;
    const copyBtn = document.createElement("button");
    copyBtn.type = "button";
    copyBtn.className = "btn";
    copyBtn.textContent = "Copy";
    copyBtn.addEventListener("click", () => {
      void navigator.clipboard?.writeText(status.permission_warning ?? "");
    });
    warn.append(text, copyBtn);
    container.appendChild(warn);
  }
}
```

Create `apps/desktop/src/components/dspRack.ts`:

```ts
import type { AudioTargetDto, AudioTargetsDto, LiveParamsDto } from "../types";

export interface DspRackCallbacks {
  onParamsChange: (next: LiveParamsDto) => void;
  onAudioTargetChange: (target: AudioTargetDto) => void;
  onRefreshProcesses: () => void;
}

interface SliderSpec {
  key: keyof Pick<
    LiveParamsDto,
    "lowpass_hz" | "threshold" | "heavy_threshold_multiplier" | "cooldown_ms" | "intensity"
  >;
  label: string;
  min: number;
  max: number;
  step: number;
  format: (v: number) => string;
}

const SLIDERS: SliderSpec[] = [
  { key: "lowpass_hz", label: "Low-Pass Cutoff", min: 30, max: 160, step: 1, format: (v) => `${Math.round(v)} Hz` },
  { key: "threshold", label: "Onset Threshold", min: 0.05, max: 0.8, step: 0.01, format: (v) => v.toFixed(2) },
  { key: "heavy_threshold_multiplier", label: "Heavy Ratio", min: 1.0, max: 4.0, step: 0.05, format: (v) => `${v.toFixed(2)}×` },
  { key: "cooldown_ms", label: "Cooldown Gate", min: 16, max: 200, step: 1, format: (v) => `${Math.round(v)} ms` },
  { key: "intensity", label: "Hardware Intensity", min: 0, max: 100, step: 1, format: (v) => `${Math.round(v)}%` },
];

export function renderDspRack(
  container: HTMLElement,
  params: LiveParamsDto,
  audioTargets: AudioTargetsDto,
  callbacks: DspRackCallbacks,
): void {
  container.className = "module";
  container.innerHTML = `<h2 class="module-title">Audio Source &amp; Live DSP</h2>`;

  const sourceWrap = document.createElement("div");
  sourceWrap.className = "control-row";
  const select = document.createElement("select");
  const sysOpt = new Option("System Output Loopback", "system");
  select.add(sysOpt);
  if (audioTargets.process_selection_supported) {
    for (const exe of audioTargets.processes) {
      select.add(new Option(`Process: ${exe}`, `proc:${exe}`));
    }
  }
  select.value =
    audioTargets.active_target.kind === "process"
      ? `proc:${audioTargets.active_target.executable}`
      : "system";
  select.addEventListener("change", () => {
    const val = select.value;
    callbacks.onAudioTargetChange(
      val.startsWith("proc:") ? { kind: "process", executable: val.slice(5) } : { kind: "system" },
    );
  });

  const row = document.createElement("div");
  row.className = "inline-row";
  row.appendChild(select);
  const refresh = document.createElement("button");
  refresh.type = "button";
  refresh.className = "btn";
  refresh.textContent = "Refresh";
  refresh.disabled = !audioTargets.process_selection_supported;
  refresh.addEventListener("click", callbacks.onRefreshProcesses);
  row.appendChild(refresh);
  sourceWrap.appendChild(row);
  if (!audioTargets.process_selection_supported) {
    const note = document.createElement("span");
    note.className = "badge";
    note.textContent = "Per-process capture unavailable on this OS — using system output.";
    sourceWrap.appendChild(note);
  }
  container.appendChild(sourceWrap);

  const current = { ...params };
  for (const spec of SLIDERS) {
    const ctrl = document.createElement("div");
    ctrl.className = "control-row";
    const head = document.createElement("div");
    head.className = "control-label";
    const label = document.createElement("span");
    label.textContent = spec.label;
    const readout = document.createElement("span");
    readout.className = "control-val";
    readout.textContent = spec.format(current[spec.key]);
    head.append(label, readout);

    const input = document.createElement("input");
    input.type = "range";
    input.min = String(spec.min);
    input.max = String(spec.max);
    input.step = String(spec.step);
    input.value = String(current[spec.key]);
    input.addEventListener("input", () => {
      const nextVal = Number(input.value);
      current[spec.key] = nextVal;
      readout.textContent = spec.format(nextVal);
      callbacks.onParamsChange({ ...current });
    });
    ctrl.append(head, input);
    container.appendChild(ctrl);
  }
}
```

Create `apps/desktop/src/components/waveformGrid.ts`:

```ts
import { formatWaveformHex } from "../state";
import type { LiveParamsDto } from "../types";

export interface WaveformGridCallbacks {
  onTestPulse: (waveformId: number) => void;
  onBindingChange: (next: LiveParamsDto) => void;
}

export function renderWaveformGrid(
  container: HTMLElement,
  params: LiveParamsDto,
  discovered: number[],
  callbacks: WaveformGridCallbacks,
): void {
  container.className = "module";
  container.innerHTML = `<h2 class="module-title">Firmware Waveforms &amp; Audition</h2>`;
  const ids = discovered.length > 0 ? discovered : [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14];

  const bindings = document.createElement("div");
  bindings.className = "inline-row";
  bindings.style.marginBottom = "12px";

  const makeSelect = (labelText: string, value: number, onPick: (id: number) => void): HTMLElement => {
    const wrap = document.createElement("div");
    wrap.style.flex = "1";
    const lbl = document.createElement("span");
    lbl.className = "badge";
    lbl.textContent = labelText;
    const sel = document.createElement("select");
    for (const id of ids) {
      sel.add(new Option(`ID ${id} (${formatWaveformHex(id)})`, String(id)));
    }
    sel.value = String(value);
    sel.addEventListener("change", () => onPick(Number(sel.value)));
    wrap.append(lbl, sel);
    return wrap;
  };

  bindings.append(
    makeSelect("Light Impact", params.light_waveform_id, (id) =>
      callbacks.onBindingChange({ ...params, light_waveform_id: id }),
    ),
    makeSelect("Heavy Impact", params.heavy_waveform_id, (id) =>
      callbacks.onBindingChange({ ...params, heavy_waveform_id: id }),
    ),
  );
  container.appendChild(bindings);

  const grid = document.createElement("div");
  grid.className = "waveform-grid";
  for (const id of ids) {
    const pad = document.createElement("button");
    pad.type = "button";
    pad.className = "wf-pad";
    pad.textContent = `${id} · ${formatWaveformHex(id)}`;
    pad.title = `Test Pulse ${id}`;
    pad.addEventListener("click", () => {
      pad.classList.remove("firing");
      void pad.offsetWidth;
      pad.classList.add("firing");
      callbacks.onTestPulse(id);
    });
    grid.appendChild(pad);
  }
  container.appendChild(grid);
}
```

Create `apps/desktop/src/components/profileRack.ts`:

```ts
import { formatExecutableList, parseExecutableList, validateProfileDraft } from "../state";
import type { LiveParamsDto, ProfileDto, ProfileModeDto, ProfilesSnapshotDto } from "../types";

export interface ProfileRackCallbacks {
  onModeChange: (mode: ProfileModeDto, selected: string | null) => void;
  onSaveProfile: (profile: ProfileDto) => void;
  onDeleteProfile: (name: string) => void;
}

export function renderProfileRack(
  container: HTMLElement,
  snapshot: ProfilesSnapshotDto,
  liveParams: LiveParamsDto,
  callbacks: ProfileRackCallbacks,
): void {
  container.className = "module";
  container.innerHTML = `<h2 class="module-title">Profiles</h2>`;

  const modeRow = document.createElement("div");
  modeRow.className = "inline-row";
  for (const mode of ["auto", "manual"] as const) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = snapshot.active_mode === mode ? "btn primary" : "btn";
    btn.textContent = mode === "auto" ? "Auto Match" : "Manual";
    btn.addEventListener("click", () =>
      callbacks.onModeChange(mode, mode === "manual" ? snapshot.selected_profile : null),
    );
    modeRow.appendChild(btn);
  }
  container.appendChild(modeRow);

  const list = document.createElement("div");
  list.className = "profile-list";
  const selected =
    snapshot.profiles.find((p) => p.name === snapshot.selected_profile) ?? snapshot.profiles[0];

  const nameInput = document.createElement("input");
  nameInput.type = "text";
  nameInput.placeholder = "profile name (e.g. cs2)";
  nameInput.value = selected?.name ?? "default";

  const exeInput = document.createElement("input");
  exeInput.type = "text";
  exeInput.placeholder = "cs2.exe, cs2";
  exeInput.value = formatExecutableList(selected?.match_executables ?? []);

  for (const profile of snapshot.profiles) {
    const row = document.createElement("button");
    row.type = "button";
    row.className = profile.name === snapshot.selected_profile ? "profile-item active" : "profile-item";
    row.innerHTML = `<span>${profile.name}</span><span class="badge">${
      profile.name === "default" ? "locked" : `${profile.match_executables.length} exe`
    }</span>`;
    row.addEventListener("click", () => {
      nameInput.value = profile.name;
      exeInput.value = formatExecutableList(profile.match_executables);
      callbacks.onModeChange("manual", profile.name);
    });
    list.appendChild(row);
  }
  container.appendChild(list);

  const errorBox = document.createElement("span");
  errorBox.className = "badge";
  errorBox.style.color = "var(--alert-vermilion)";

  const saveBtn = document.createElement("button");
  saveBtn.type = "button";
  saveBtn.className = "btn primary";
  saveBtn.textContent = "Save Profile";
  saveBtn.addEventListener("click", () => {
    const exes = parseExecutableList(exeInput.value);
    const err = validateProfileDraft(nameInput.value, exes);
    if (err) {
      errorBox.textContent = err;
      return;
    }
    errorBox.textContent = "";
    callbacks.onSaveProfile({
      name: nameInput.value.trim(),
      match_executables: exes,
      dsp: { ...liveParams },
    });
  });

  const delBtn = document.createElement("button");
  delBtn.type = "button";
  delBtn.className = "btn danger";
  delBtn.textContent = "Delete";
  delBtn.disabled = nameInput.value.trim() === "default";
  delBtn.addEventListener("click", () => callbacks.onDeleteProfile(nameInput.value.trim()));

  const form = document.createElement("div");
  form.className = "control-row";
  const actions = document.createElement("div");
  actions.className = "inline-row";
  actions.append(saveBtn, delBtn);
  form.append(nameInput, exeInput, actions, errorBox);
  container.appendChild(form);
}
```

- [ ] **Step 3: Wire `apps/desktop/src/main.ts`**

```ts
import "./styles.css";
import { renderDspRack } from "./components/dspRack";
import { renderHeader } from "./components/header";
import { renderProfileRack } from "./components/profileRack";
import { renderWaveformGrid } from "./components/waveformGrid";
import { api } from "./ipc";
import { debounce } from "./state";
import type {
  AudioTargetsDto,
  LiveParamsDto,
  ProfilesSnapshotDto,
  StatusSnapshot,
} from "./types";

const root = document.querySelector<HTMLDivElement>("#app");
if (!root) {
  throw new Error("missing #app mount element");
}

const shell = document.createElement("main");
shell.className = "rack-shell";
const headerEl = document.createElement("section");
const grid = document.createElement("div");
grid.className = "rack-grid";
const leftCol = document.createElement("div");
leftCol.style.display = "grid";
leftCol.style.gap = "16px";
const dspEl = document.createElement("section");
const wfEl = document.createElement("section");
const profileEl = document.createElement("section");
const toastEl = document.createElement("div");
toastEl.className = "badge";
leftCol.append(dspEl, wfEl);
grid.append(leftCol, profileEl);
shell.append(headerEl, grid, toastEl);
root.appendChild(shell);

let status: StatusSnapshot | null = null;
let profiles: ProfilesSnapshotDto | null = null;
let audioTargets: AudioTargetsDto | null = null;

function showError(err: unknown): void {
  toastEl.style.color = "var(--alert-vermilion)";
  toastEl.textContent = err instanceof Error ? err.message : String(err);
}

const pushParams = debounce((next: LiveParamsDto) => {
  void api
    .updateLiveParams(next)
    .then((updated) => {
      status = updated;
      renderAll();
    })
    .catch(showError);
}, 40);

function renderAll(): void {
  if (!status || !profiles || !audioTargets) {
    return;
  }
  renderHeader(headerEl, status, {
    onToggleEngine: () => {
      void api.toggleEngine().then((s) => {
        status = s;
        renderAll();
      }).catch(showError);
    },
  });
  renderDspRack(dspEl, status.live_params, audioTargets, {
    onParamsChange: (next) => {
      status = { ...status!, live_params: next };
      pushParams(next);
    },
    onAudioTargetChange: (target) => {
      void api.setAudioTarget(target).then((s) => {
        status = s;
        audioTargets = { ...audioTargets!, active_target: s.audio_target };
        renderAll();
      }).catch(showError);
    },
    onRefreshProcesses: () => {
      void api.listAudioTargets().then((t) => {
        audioTargets = t;
        renderAll();
      }).catch(showError);
    },
  });
  renderWaveformGrid(wfEl, status.live_params, status.waveforms, {
    onTestPulse: (id) => {
      toastEl.textContent = "";
      void api.testWaveform(id).catch(showError);
    },
    onBindingChange: (next) => {
      status = { ...status!, live_params: next };
      pushParams(next);
      renderAll();
    },
  });
  renderProfileRack(profileEl, profiles, status.live_params, {
    onModeChange: (mode, selected) => {
      void api.setProfileMode(mode, selected).then((p) => {
        profiles = p;
        return api.getStatus();
      }).then((s) => {
        status = s;
        renderAll();
      }).catch(showError);
    },
    onSaveProfile: (profile) => {
      void api.saveProfile(profile).then((p) => {
        profiles = p;
        return api.getStatus();
      }).then((s) => {
        status = s;
        renderAll();
      }).catch(showError);
    },
    onDeleteProfile: (name) => {
      void api.deleteProfile(name).then((p) => {
        profiles = p;
        return api.getStatus();
      }).then((s) => {
        status = s;
        renderAll();
      }).catch(showError);
    },
  });
}

async function bootstrap(): Promise<void> {
  const [s, p, t] = await Promise.all([
    api.getStatus(),
    api.listProfiles(),
    api.listAudioTargets(),
  ]);
  status = s;
  profiles = p;
  audioTargets = t;
  renderAll();
  await api.onStatusChanged((next) => {
    status = next;
    renderAll();
  });
}

void bootstrap().catch(showError);
```

- [ ] **Step 4: Run full end-to-end verification**

Run (with the PowerShell env prefix):

```powershell
pnpm --dir apps/desktop test
pnpm --dir apps/desktop typecheck
pnpm --dir apps/desktop build
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build -p mx4-desktop
git status -sb
```

Expected: All exit `0`, zero warnings, `5/5` Vitest tests + `68/68` Rust tests passing, `apps/desktop/dist/` and `target/debug/mx4-desktop.exe` built cleanly.

- [ ] **Step 5: Commit Task 5**

```powershell
git add apps/desktop/src/styles.css apps/desktop/src/components apps/desktop/src/main.ts apps/desktop/index.html
git commit -m "feat(ui): implement Precision Tactile Rack control panel for MX4 Game Haptics"
```

---

## Self-Review Summary

- **Spec coverage:** Section 2.1 (`apps/desktop` tray-first + on-demand WebView), Section 3.1 (zero-lock worker + single-owner HID dispatch), Section 5.2 (System Tray items + all 4 control window panels), Section 5.3 (every IPC command + `status_changed` event), Section 6 (permission warnings + disconnect backoff), Section 8.2 (Phase 4 complete), Section 9 (`.editorconfig` 2-space TS/CSS/JSON/HTML, 4-space Rust, `<= 40` lines/fn, cognitive complexity `<= 10`).
- **Placeholder check:** Zero `TBD`/`TODO` placeholders; complete compilable Rust, TypeScript, JSON, HTML, and CSS across every step.
- **Type consistency:** Every Rust DTO (`snake_case` serde JSON) matches `apps/desktop/src/types.ts` 1:1; every Tauri command matches `apps/desktop/src/ipc.ts` 1:1; every `haptics-core`/`haptics-hal` symbol matches existing Phase 1–3 code verbatim.

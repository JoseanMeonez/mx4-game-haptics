# MX4 Game Haptics

Ultra-low-latency, cross-platform **audio-to-haptics** engine and tray desktop app for the **Logitech MX Master 4**. It captures game audio, isolates low-frequency impact transients with a small zero-allocation DSP pipeline, and drives the mouse's hardware haptic actuator directly over **HID++ 2.0 feature `0x19b0` (`hapticFeedback`)**.

No Logi Options+ and no Logi Actions SDK required.

> **Unofficial community project.** This project is not affiliated with, endorsed by, or sponsored by Logitech. "Logitech", "MX Master", "Logi Bolt", and related marks belong to their respective owners. Use at your own risk.

## Easy Install (No Coding Required)

Download the latest build from **[GitHub Releases](https://github.com/JoseanMeonez/mx4-game-haptics/releases)**:

### Windows 10 / 11

1. Download **one** of these files:
   - **Installer (easiest):** `MX4.Game.Haptics_<version>_x64-setup.exe` (or `.msi`) — double-click to install.
   - **Portable executable (no install):** `mx4-desktop-<version>-windows-x64-portable.zip` — extract and double-click `mx4-desktop.exe`.
2. Open **MX4 Game Haptics** — it starts quietly in your **System Tray** (bottom-right taskbar arrow `^`). Click the tray icon to open the control panel.
3. Keep **System Output** selected (or pick a specific game `.exe`), leave the switch **Active**, and play. You can close the window with `X` — haptics keep running in the background.

### Linux (PipeWire)

1. Download `MX4.Game.Haptics_<version>_amd64.AppImage` (mark executable with `chmod +x` and run) or install `MX4.Game.Haptics_<version>_amd64.deb` (`sudo apt install ./MX4.Game.Haptics_*.deb`).
2. Allow mouse access once (then replug your mouse or sign out/in):

```sh
echo 'KERNEL=="hidraw*", SUBSYSTEM=="hidraw", ATTRS{idVendor}=="046d", TAG+="uaccess"' \
  | sudo tee /etc/udev/rules.d/70-logitech-mx4.rules
sudo udevadm control --reload-rules && sudo udevadm trigger
```

### macOS 14.2+

1. Download `MX4.Game.Haptics_<version>_aarch64.dmg` and drag **MX4 Game Haptics** into **Applications**.
2. First launch: right-click → **Open** (the community build is unsigned), then allow **Screen & System Audio Recording** in **System Settings → Privacy & Security**.

## How It Works

```mermaid
flowchart LR
    A["Game or Cloud Stream<br/>(Local / GeForce NOW)"] --> B["OS Audio Loopback<br/>WASAPI · PipeWire · CoreAudio"]
    B --> C["Lock-Free Ring Buffer<br/>Mono f32 · 128-sample blocks"]
    C --> D["Real-Time DSP<br/>130 Hz Low-Pass → Onset → Cooldown"]
    D --> E["HID++ 2.0 (0x19b0)<br/>20-byte Raw Report"]
    E --> F["MX Master 4 Actuator<br/>Light (ID 4) / Heavy (ID 1)"]
```

- **Direct raw HID++ 2.0**: discovers the `0x19b0` feature slot via `IRoot (0x0000)` on every connect; never hardcodes the slot index.
- **Real-time safe hot path**: the audio callback only converts to mono, pushes into a preallocated ring buffer, and wakes the worker via lock-free `Thread::unpark()`; the DSP/HID worker reads an `AtomicConfig` snapshot with zero heap allocations or mutex locks.
- **Tray-first desktop app**: the control window is created on demand and destroyed on close so background CPU and memory stay minimal while gaming.

## Workspace Architecture

Hexagonal Cargo workspace with a Tauri v2 desktop shell. Domain logic has no OS or UI dependencies.

| Path | Responsibility |
| :--- | :--- |
| `crates/haptics-core` | Pure domain: ports/traits, `AtomicConfig`, biquad low-pass, dual-envelope onset detector, HID++ 2.0 codec, SPSC worker loop. |
| `crates/haptics-hal` | OS adapters: hidapi HID++ transport, WASAPI / PipeWire / CoreAudio capture, TOML profile store, foreground app detection, mock doubles. |
| `crates/haptics-cli` | Headless diagnostics: `probe`, `play`, `bench`, `listen`, `profiles`, `active-app`. |
| `apps/desktop` | Tauri v2 tray app and Vite/TypeScript control UI (DSP rack, waveform audition, audio source, profiles). |

## Requirements & Build Guide

### 1. Hardware & OS Requirements

| Requirement | Minimum / Supported | Notes |
| :--- | :--- | :--- |
| **Mouse** | Logitech MX Master 4 | Paired via **Logi Bolt** (~1 ms radio polling, recommended) or **Bluetooth LE** (~7.5–15 ms). |
| **Windows** | Windows 10 (2004+) / Windows 11 | Uses WASAPI native loopback (system output or per-process). WebView2 runtime required for the desktop UI (preinstalled on Windows 11). |
| **Linux** | Modern distro with PipeWire | Uses PipeWire monitor capture + `hidraw` (requires the udev rule below). |
| **macOS** | macOS 14.2+ (Sonoma or newer) | Uses CoreAudio Process Tap; grant **Screen & System Audio Recording** permission. |

### 2. Developer Toolchain (Building from Source)

```mermaid
flowchart TD
    R["1. Install Rust + Node.js + pnpm"] --> OS["2. Install OS Native Libraries<br/>(WebView2 / PipeWire+WebKitGTK / Xcode CLT)"]
    OS --> FE["3. Build Frontend Assets<br/>pnpm --dir apps/desktop install && build"]
    FE --> BIN["4. Build Rust Workspace or Tauri App<br/>cargo build --release / cargo tauri build"]
```

| Tool | Recommended Version | Needed For |
| :--- | :--- | :--- |
| **Rust & Cargo** | Stable (Edition 2021) | Core DSP engine, HAL, CLI, and Tauri backend (`rustup.rs`). |
| **Node.js** | 20+ (24 LTS recommended) | Building the Vite/TypeScript desktop control panel. |
| **pnpm** | 11+ | Installing and building `apps/desktop`. |
| **Tauri CLI v2** | `^2` (`cargo install tauri-cli --version "^2" --locked`) | Creating `.msi`/`.exe`/`.deb`/`.AppImage`/`.dmg` installers or running `cargo tauri dev`. |
| **OS Build Tools** | MSVC or MinGW-w64 (Windows) · `apt` libs (Linux) · Xcode CLT (macOS) | Native compilation of `hidapi`, audio APIs, and Tauri WebView bindings. |

### 3. Platform Setup Steps

#### Windows 10 / 11

1. Install [Rust](https://rustup.rs) (MSVC or GNU toolchain), [Node.js 24](https://nodejs.org), and [pnpm](https://pnpm.io).
2. Ensure Microsoft Edge WebView2 Runtime is installed (built into Windows 11).
3. Build and run:

```powershell
pnpm --dir apps/desktop install
pnpm --dir apps/desktop build
cargo build -p mx4-desktop --release
# Launch the standalone tray app:
.\target\release\mx4-desktop.exe
```

#### Linux (Ubuntu / Debian)

1. Install native audio, HID, and Tauri WebKitGTK build libraries:

```sh
sudo apt-get update
sudo apt-get install -y \
  libudev-dev libhidapi-dev libpipewire-0.3-dev libclang-dev pkg-config \
  libgtk-3-dev libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
  libssl-dev libfuse2
```

2. Allow non-root `hidraw` access to the MX Master 4 via udev:

```sh
echo 'KERNEL=="hidraw*", SUBSYSTEM=="hidraw", ATTRS{idVendor}=="046d", TAG+="uaccess"' \
  | sudo tee /etc/udev/rules.d/70-logitech-mx4.rules
sudo udevadm control --reload-rules && sudo udevadm trigger
```

Replug the mouse (or sign out and back in) after adding the rule.

3. Build the frontend and desktop app:

```sh
pnpm --dir apps/desktop install
pnpm --dir apps/desktop build
cargo build -p mx4-desktop --release
```

#### macOS 14.2+

1. Install Xcode Command Line Tools (`xcode-select --install`), Rust, Node.js, and pnpm.
2. Build the frontend and desktop app:

```sh
pnpm --dir apps/desktop install
pnpm --dir apps/desktop build
cargo build -p mx4-desktop --release
```

3. Grant **Screen & System Audio Recording** in **System Settings → Privacy & Security** so CoreAudio Process Tap can capture audio (local dev builds must be code-signed with `NSAudioCaptureUsageDescription` in `Info.plist`).

## Quick Start (CLI & Tauri Dev)

```sh
# Build the workspace
cargo build --workspace

# Query the mouse: transport, device index, 0x19b0 slot, waveform bitmask
cargo run -p haptics-cli -- probe

# Audition a single waveform
cargo run -p haptics-cli -- play 4 --intensity 80

# Measure DSP + encoding latency with mock sink/source
cargo run -p haptics-cli -- bench --blocks 1000

# Capture live audio and drive the mouse (Ctrl+C to stop)
cargo run -p haptics-cli -- listen
cargo run -p haptics-cli -- listen --process cs2.exe --lowpass 130 --threshold 0.02 --cooldown 40 --intensity 80
```

### Desktop app

```sh
pnpm --dir apps/desktop install

# One-time: install the Tauri v2 CLI
cargo install tauri-cli --version "^2" --locked

# Tray app with dev server
cd apps/desktop && cargo tauri dev

# Release bundle
cd apps/desktop && cargo tauri build
```

### Profiles

Profiles and the active audio target are stored in the OS configuration directory:

- Windows: `%APPDATA%\mx4-game-haptics\profiles.toml`
- Linux: `~/.config/mx4-game-haptics/profiles.toml`
- macOS: `~/Library/Application Support/mx4-game-haptics/profiles.toml`

`listen --auto-profile` and the desktop app switch profiles by matching the foreground executable (polled at ~1 Hz). Manage profiles with `cargo run -p haptics-cli -- profiles` or the desktop UI.

## Releases & Downloads

Prebuilt artifacts are attached to [GitHub Releases](https://github.com/JoseanMeonez/mx4-game-haptics/releases):

- **Windows**: `.msi` installer, NSIS `-setup.exe`, and portable `mx4-desktop-<version>-windows-x64-portable.zip` (ready-to-run `mx4-desktop.exe`)
- **Linux**: `.deb` package and `.AppImage`
- **macOS**: `.dmg` (unsigned build; allow it via right-click **Open** or System Settings if Gatekeeper blocks it)
- **`haptics-cli`**: per-OS/architecture `.zip` (Windows) or `.tar.gz` (Linux/macOS)
- **`SHA256SUMS.txt`**: checksums for every release asset

Pushing a `vX.Y.Z` tag (or manually running the **Release** workflow) builds all bundles, generates checksums, and opens a **draft** GitHub Release for maintainer review before publication.

## Default DSP Tuning

| Parameter | Default | Range |
| :--- | :---: | :---: |
| Low-pass cutoff | **130 Hz** | 30–160 Hz |
| Onset threshold | **0.03** | 0.001–1.0 |
| Heavy impact multiplier | **1.75x** | 1.0–10.0x |
| Cooldown | **40 ms** | 16–500 ms |
| Hardware intensity | **80%** | 0–100% |
| Light waveform ID | **4** (`subtle_collision`) | firmware-discovered |
| Heavy waveform ID | **1** (`damp_state_change`) | firmware-discovered |

By default, events are classified by attack character (Soft/Sharp/Damp/Sustained using waveform IDs 4/2/3/9) with a 300 ms sustained-only lockout; the Light/Heavy IDs remain as the legacy fallback when character mode is disabled.

All values are live-tunable from the desktop UI and written atomically to the DSP worker; only enable state and intensity changes trigger a hardware configuration sync.

## Cloud Gaming

Because capture reads the OS audio output rather than injecting into the game, cloud gaming works out of the box: **GeForce NOW**, Xbox Cloud Gaming, Amazon Luna, and any other stream or browser client produce the same low-frequency transients as local games. No game hooks, overlays, or anti-cheat interactions are involved — haptics are dispatched straight to the mouse over HID++.

On Windows, keep the target on system loopback (or select the streaming client's executable for per-process loopback). Expect the usual ~8–19 ms engine-plus-link latency on top of the stream's own input-to-photon delay.

## Known Limitations

- The MX Master 4 wireless link is capped at 125 Hz (8 ms), and the actuator plays discrete firmware waveforms rather than continuous analog rumble.
- v1 does not intercept gamepad rumble, read game telemetry, or include custom waveform/curve editors.

## Contributing & Security

See [CONTRIBUTING.md](CONTRIBUTING.md) for build, style, and test rules, and [SECURITY.md](SECURITY.md) for private vulnerability reporting.

## License

[GNU GPLv3](LICENSE) © 2026 JoseanMeonez

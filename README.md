# MX4 Game Haptics

Ultra-low-latency, cross-platform **audio-to-haptics** engine and tray desktop app for the **Logitech MX Master 4**. It captures game audio, isolates low-frequency impact transients with a small zero-allocation DSP pipeline, and drives the mouse's hardware haptic actuator directly over **HID++ 2.0 feature `0x19b0` (`hapticFeedback`)**.

No Logi Options+ and no Logi Actions SDK required.

> **Unofficial community project.** This project is not affiliated with, endorsed by, or sponsored by Logitech. "Logitech", "MX Master", "Logi Bolt", and related marks belong to their respective owners. Use at your own risk.

## How It Works

```text
Game audio (WASAPI loopback / PipeWire monitor / CoreAudio Process Tap)
  -> lock-free SPSC ring buffer (mono f32)
  -> DSP: Butterworth low-pass -> dual-envelope onset detector -> light/heavy classifier -> cooldown gate
  -> HID++ 2.0 long report 0x11, feature 0x19b0 fn=4 play(waveform_id)
  -> MX Master 4 actuator (125 Hz wireless link)
```

- **Direct raw HID++ 2.0**: discovers the `0x19b0` feature slot via `IRoot (0x0000)` on every connect; never hardcodes the slot index.
- **Real-time safe hot path**: the audio callback only converts to mono and pushes into a preallocated ring buffer; the DSP/HID worker reads a lock-free `AtomicConfig` snapshot. No allocations, locks, or blocking waits in either loop.
- **Tray-first desktop app**: the control window is created on demand and destroyed on close so background CPU and memory stay minimal while gaming.

## Workspace Architecture

Hexagonal Cargo workspace with a Tauri v2 desktop shell. Domain logic has no OS or UI dependencies.

| Path | Responsibility |
| :--- | :--- |
| `crates/haptics-core` | Pure domain: ports/traits, `AtomicConfig`, biquad low-pass, dual-envelope onset detector, HID++ 2.0 codec, SPSC worker loop. |
| `crates/haptics-hal` | OS adapters: hidapi HID++ transport, WASAPI / PipeWire / CoreAudio capture, TOML profile store, foreground app detection, mock doubles. |
| `crates/haptics-cli` | Headless diagnostics: `probe`, `play`, `bench`, `listen`, `profiles`, `active-app`. |
| `apps/desktop` | Tauri v2 tray app and Vite/TypeScript control UI (DSP rack, waveform audition, audio source, profiles). |

## Platform Support

| Platform | Audio capture | Mouse access | Notes |
| :--- | :--- | :--- | :--- |
| **Windows 10/11** | WASAPI event-driven loopback, including per-process loopback (Windows 10 2004+) | Raw HID via `hidapi` | Primary target. Requires WebView2 and MSVC build tools for the desktop app. |
| **Linux** | PipeWire monitor stream | `hidraw` via `hidapi` | Requires the udev rule below and `libudev-dev`, `libhidapi-dev`, `libpipewire-0.3-dev`, `libclang-dev`, `pkg-config`, plus Tauri GTK/WebKitGTK libraries. |
| **macOS 14.2+** | CoreAudio Process Tap | IOHID via `hidapi` | Grant **Screen & System Audio Recording** permission; local development builds must be code-signed with `NSAudioCaptureUsageDescription` in `Info.plist`. |

### Linux udev rule

```sh
echo 'KERNEL=="hidraw*", SUBSYSTEM=="hidraw", ATTRS{idVendor}=="046d", TAG+="uaccess"' \
  | sudo tee /etc/udev/rules.d/70-logitech-mx4.rules
sudo udevadm control --reload-rules && sudo udevadm trigger
```

Replug the mouse (or sign in again) after installing the rule.

### Prerequisites

- Rust stable (edition 2021)
- Node.js and pnpm (desktop UI only)
- An MX Master 4 paired over Logi Bolt (2.4 GHz) or Bluetooth LE
- Linux build dependencies: `libudev-dev libhidapi-dev libpipewire-0.3-dev libclang-dev pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev`

## Quick Start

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

- **Windows**: `.msi` installer and NSIS `-setup.exe`
- **Linux**: `.deb` package and `.AppImage`
- **macOS**: `.dmg` (unsigned build; allow it via right-click **Open** or System Settings if Gatekeeper blocks it)
- **`haptics-cli`**: per-OS/architecture `.zip` (Windows) or `.tar.gz` (Linux/macOS)
- **`SHA256SUMS.txt`**: checksums for every release asset

Pushing a `vX.Y.Z` tag (or manually running the **Release** workflow) builds all bundles, generates checksums, and opens a **draft** GitHub Release for maintainer review before publication.

## Default DSP Tuning

| Parameter | Default | Range |
| :--- | :---: | :---: |
| Low-pass cutoff | **130 Hz** | 30–160 Hz |
| Onset threshold | **0.02** | 0.001–1.0 |
| Heavy impact multiplier | **1.75x** | 1.0–10.0x |
| Cooldown | **40 ms** | 16–500 ms |
| Hardware intensity | **80%** | 0–100% |
| Light waveform ID | **4** (`subtle_collision`) | firmware-discovered |
| Heavy waveform ID | **1** (`damp_state_change`) | firmware-discovered |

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

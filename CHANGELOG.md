# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-26

### Added

- Cross-platform audio-to-haptics engine for the Logitech MX Master 4 over raw HID++ 2.0 feature `0x19b0` (`hapticFeedback`), with `IRoot` feature discovery and configuration/status sync.
- `haptics-core` domain crate: lock-free `AtomicConfig`, biquad low-pass filter, dual-envelope onset detector, light/heavy classifier, cooldown gate, HID++ 2.0 codec, and SPSC worker loop.
- `haptics-hal` platform crate: hidapi transport, WASAPI loopback (including per-process loopback on Windows 10 2004+), PipeWire monitor capture, CoreAudio Process Tap (macOS 14.2+), TOML profile store, foreground app detection, and deterministic mock doubles.
- `haptics-cli` diagnostics: `probe`, `play`, `bench`, `listen`, `profiles`, and `active-app` commands.
- Tauri v2 tray-first desktop app with an on-demand control window, live DSP controls, waveform audition, audio source selection, and per-game profiles.
- Default tuning: 130 Hz low-pass, 0.02 onset threshold, 1.75x heavy multiplier, 40 ms cooldown, 80% hardware intensity, waveforms 4 (light) and 1 (heavy).
- Open-source project files: GNU GPLv3 license, README, contributing guide, security policy, issue/PR templates, CI, and draft release workflow.

[Unreleased]: https://github.com/JoseanMeonez/mx4-game-haptics/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/JoseanMeonez/mx4-game-haptics/releases/tag/v0.1.0

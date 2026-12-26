# Security Policy

## Supported Versions

Only the latest commit on the default branch (pre-1.0, `0.1.x`) receives security fixes.

## Reporting a Vulnerability

Please **do not** open a public issue for security problems. Report them privately through [GitHub Security Advisories](https://github.com/JoseanMeonez/mx4-game-haptics/security/advisories/new).

Include:

- A description of the issue and its impact
- Affected platform(s), commit or version
- Reproduction steps or a proof of concept
- Any suggested mitigation

This is a volunteer-maintained project; reports are acknowledged and triaged on a best-effort basis, typically within a few days.

## Scope

MX4 Game Haptics runs entirely on the local machine:

- Raw HID access to Logitech devices (`VID 0x046d`) for HID++ 2.0 frames and `0x19b0` haptic commands
- Local audio capture through WASAPI loopback, PipeWire monitor, or CoreAudio Process Tap
- Local `profiles.toml` storage in the OS configuration directory

There are no network services, accounts, telemetry, or cloud processing.

In scope:

- Memory-safety bugs in `unsafe` FFI code (for example the macOS CoreAudio bindings)
- Input validation issues in profile deserialization or Tauri IPC commands
- Permission or privilege-scope bugs (for example writing outside the configuration directory)
- Supply-chain issues in shipped dependencies

Out of scope:

- Vulnerabilities in Logitech hardware, firmware, Logi Options+, or other vendor software
- Issues that require prior physical access to an unlocked machine
- Expected behavior after the user grants OS audio-capture or HID permissions
- Robustness issues in `profiles.toml` without a security impact

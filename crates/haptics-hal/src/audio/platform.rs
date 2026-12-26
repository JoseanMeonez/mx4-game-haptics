pub const DEFAULT_CAPTURE_SAMPLE_RATE: usize = 48_000;
pub const DEFAULT_CAPTURE_CHANNELS: usize = 2;

/// Actionable Linux `hidraw` udev permission hint for Logitech VID `0x046d`.
#[must_use]
pub fn linux_udev_permission_hint(detail: &str) -> String {
    format!(
        "{detail} — add /etc/udev/rules.d/70-logitech-mx4.rules with \
         `KERNEL==\"hidraw*\", SUBSYSTEM==\"hidraw\", ATTRS{{idVendor}}==\"046d\", TAG+=\"uaccess\"` \
         and reload udev rules."
    )
}

/// Actionable macOS TCC audio-capture guidance for CoreAudio Process Tap.
#[must_use]
pub fn macos_tcc_permission_hint(detail: &str) -> String {
    format!(
        "{detail} — grant audio capture permission (kTCCServiceAudioCapture) in System Settings \
         -> Privacy & Security -> Screen & System Audio Recording, and ensure local development \
         builds are code-signed with NSAudioCaptureUsageDescription in Info.plist."
    )
}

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

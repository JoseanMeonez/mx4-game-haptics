use core::fmt;

use crate::config::ProfileCollection;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImpactLevel {
    Light,
    Heavy,
    Sharp,
    Damp,
    Sustained,
    Tail,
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

pub mod proc_name;
pub mod schema;
pub mod toml_store;
pub mod watcher;

#[cfg(target_os = "linux")]
pub mod active_app_linux;
#[cfg(target_os = "macos")]
pub mod active_app_macos;
#[cfg(windows)]
pub mod active_app_windows;

pub use proc_name::{
    executable_from_path_str, executable_from_proc_comm, executable_from_proc_exe,
};
pub use schema::{parse_profiles_toml, serialize_profiles_toml};
pub use toml_store::{
    default_profiles_path, TomlProfileStore, CONFIG_DIR_NAME, PROFILES_FILE_NAME,
};
pub use watcher::{ActiveAppWatcher, DEFAULT_POLL_INTERVAL_MS};

#[cfg(windows)]
pub type PlatformActiveAppDetector = active_app_windows::Win32ActiveAppDetector;
#[cfg(target_os = "linux")]
pub type PlatformActiveAppDetector = active_app_linux::LinuxActiveAppDetector;
#[cfg(target_os = "macos")]
pub type PlatformActiveAppDetector = active_app_macos::MacOsActiveAppDetector;

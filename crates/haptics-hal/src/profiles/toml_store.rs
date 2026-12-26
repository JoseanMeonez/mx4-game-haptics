use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use directories::BaseDirs;
use haptics_core::config::ProfileCollection;
use haptics_core::ports::{HapticError, ProfileStore};

use crate::profiles::schema::{parse_profiles_toml, serialize_profiles_toml};

pub const CONFIG_DIR_NAME: &str = "mx4-game-haptics";
pub const PROFILES_FILE_NAME: &str = "profiles.toml";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Resolves the OS-standard `profiles.toml` path matching spec Section 5.1.
pub fn default_profiles_path() -> Result<PathBuf, HapticError> {
    let base = BaseDirs::new()
        .ok_or_else(|| HapticError::Storage("unable to resolve OS config directory".to_owned()))?;
    Ok(base
        .config_dir()
        .join(CONFIG_DIR_NAME)
        .join(PROFILES_FILE_NAME))
}

/// Atomic TOML-backed implementation of `ProfileStore`.
#[derive(Debug, Clone)]
pub struct TomlProfileStore {
    path: PathBuf,
}

impl TomlProfileStore {
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn with_default_path() -> Result<Self, HapticError> {
        Ok(Self::new(default_profiles_path()?))
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl ProfileStore for TomlProfileStore {
    fn load(&self) -> Result<ProfileCollection, HapticError> {
        match fs::read_to_string(&self.path) {
            Ok(raw) => parse_profiles_toml(&raw),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(ProfileCollection::default()),
            Err(err) => Err(HapticError::Storage(err.to_string())),
        }
    }

    fn save(&self, profiles: &ProfileCollection) -> Result<(), HapticError> {
        let serialized = serialize_profiles_toml(profiles)?;
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|err| HapticError::Storage(err.to_string()))?;
            }
        }
        let tmp_path = temp_sibling_path(&self.path);
        if let Err(err) = write_and_sync(&tmp_path, serialized.as_bytes()) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }
        if let Err(err) = fs::rename(&tmp_path, &self.path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(HapticError::Storage(err.to_string()));
        }
        Ok(())
    }
}

fn temp_sibling_path(path: &Path) -> PathBuf {
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(PROFILES_FILE_NAME);
    path.with_file_name(format!("{file_name}.{}.{seq}.tmp", std::process::id()))
}

fn write_and_sync(path: &Path, bytes: &[u8]) -> Result<(), HapticError> {
    let mut file = File::create(path).map_err(|err| HapticError::Storage(err.to_string()))?;
    file.write_all(bytes)
        .map_err(|err| HapticError::Storage(err.to_string()))?;
    file.sync_all()
        .map_err(|err| HapticError::Storage(err.to_string()))
}

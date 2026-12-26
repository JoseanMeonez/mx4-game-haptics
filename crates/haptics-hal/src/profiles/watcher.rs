use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use haptics_core::config::{AtomicConfig, ProfileCollection};
use haptics_core::ports::{ActiveAppDetector, HapticError};
use haptics_core::profiles::{ProfileSwitchEvent, ProfileSwitcher};

pub const DEFAULT_POLL_INTERVAL_MS: u64 = 1_000;

struct StopSignal {
    stopped: Mutex<bool>,
    wake: Condvar,
}

impl StopSignal {
    fn new() -> Self {
        Self {
            stopped: Mutex::new(false),
            wake: Condvar::new(),
        }
    }

    fn request_stop(&self) {
        if let Ok(mut guard) = self.stopped.lock() {
            *guard = true;
            self.wake.notify_all();
        }
    }

    fn wait_timeout(&self, duration: Duration) -> bool {
        let Ok(guard) = self.stopped.lock() else {
            return true;
        };
        if *guard {
            return true;
        }
        let (guard, _) = self
            .wake
            .wait_timeout(guard, duration)
            .unwrap_or_else(|e| e.into_inner());
        *guard
    }
}

/// Low-frequency background watcher that resolves profiles and updates `AtomicConfig`.
pub struct ActiveAppWatcher {
    stop: Arc<StopSignal>,
    handle: Option<JoinHandle<()>>,
}

impl ActiveAppWatcher {
    pub fn start<D, F>(
        collection: Arc<Mutex<ProfileCollection>>,
        config: Arc<AtomicConfig>,
        detector: D,
        poll_interval: Duration,
        mut on_switch: F,
    ) -> Result<Self, HapticError>
    where
        D: ActiveAppDetector + Send + 'static,
        F: FnMut(ProfileSwitchEvent) + Send + 'static,
    {
        let stop = Arc::new(StopSignal::new());
        let stop_thread = Arc::clone(&stop);
        let handle = thread::Builder::new()
            .name("mx4-active-app-watcher".to_owned())
            .spawn(move || {
                let mut switcher = ProfileSwitcher::new();
                loop {
                    let event = run_tick(&collection, &detector, &config, &mut switcher);
                    if let Some(ev) = event {
                        on_switch(ev);
                    }
                    if stop_thread.wait_timeout(poll_interval) {
                        break;
                    }
                }
            })
            .map_err(|err| HapticError::Storage(err.to_string()))?;
        Ok(Self {
            stop,
            handle: Some(handle),
        })
    }

    pub fn stop(&mut self) {
        self.stop.request_stop();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ActiveAppWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_tick(
    collection: &Mutex<ProfileCollection>,
    detector: &dyn ActiveAppDetector,
    config: &AtomicConfig,
    switcher: &mut ProfileSwitcher,
) -> Option<ProfileSwitchEvent> {
    let snapshot = collection.lock().ok()?.clone();
    switcher.tick(&snapshot, detector, config)
}

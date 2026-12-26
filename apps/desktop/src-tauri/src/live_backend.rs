#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(target_os = "macos")]
use std::sync::Arc;

use haptics_core::engine::AudioProducer;
use haptics_core::ports::{AudioSource, AudioTarget, HapticError};
use haptics_hal::audio::create_platform_audio_source;
use haptics_hal::hid::open_mx4_sink;

use crate::worker::{ConnectedBackend, EngineBackend};

/// Production backend binding real MX Master 4 HID++ I/O and native OS audio loopback.
#[derive(Default)]
pub struct LiveEngineBackend {
    #[cfg(target_os = "macos")]
    tcc_warning: Arc<AtomicBool>,
}

impl LiveEngineBackend {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl EngineBackend for LiveEngineBackend {
    fn connect(&mut self) -> Result<ConnectedBackend, HapticError> {
        let (sink, session) = open_mx4_sink()?;
        Ok(ConnectedBackend {
            sink: Box::new(sink),
            transport: session.transport_kind,
            waveforms: session.capabilities.supported_waveforms(),
            warning: None,
        })
    }

    fn create_audio_source(&mut self, producer: AudioProducer) -> Box<dyn AudioSource + Send> {
        let source = create_platform_audio_source(producer);
        #[cfg(target_os = "macos")]
        {
            self.tcc_warning = source.tcc_suspected_flag();
        }
        Box::new(TrackedAudioSource { inner: source })
    }

    fn list_audio_processes(&self) -> (bool, Vec<String>) {
        list_platform_processes()
    }

    fn permission_warning(&self) -> Option<String> {
        #[cfg(target_os = "macos")]
        if self.tcc_warning.load(Ordering::Relaxed) {
            return Some(haptics_hal::audio::platform::macos_tcc_permission_hint(
                "CoreAudio Process Tap returned sustained silence",
            ));
        }
        None
    }
}

#[must_use]
pub fn list_platform_processes() -> (bool, Vec<String>) {
    #[cfg(windows)]
    {
        (
            true,
            haptics_hal::audio::process_lookup::list_running_executables(),
        )
    }
    #[cfg(not(windows))]
    {
        (false, Vec::new())
    }
}

struct TrackedAudioSource {
    inner: haptics_hal::audio::PlatformAudioSource,
}

impl AudioSource for TrackedAudioSource {
    fn start(&mut self, target: &AudioTarget) -> Result<(), HapticError> {
        self.inner.start(target)
    }

    fn stop(&mut self) {
        self.inner.stop();
    }
}

use haptics_core::engine::AudioProducer;

pub mod coreaudio_bridge;
pub mod pcm;
pub mod pipewire_bridge;
pub mod platform;

#[cfg(target_os = "macos")]
pub mod coreaudio_ffi;
#[cfg(target_os = "macos")]
pub mod coreaudio_source;
#[cfg(target_os = "linux")]
pub mod pipewire_source;
#[cfg(windows)]
pub mod process_lookup;
#[cfg(windows)]
pub mod wasapi_source;

#[cfg(target_os = "macos")]
pub use coreaudio_source::CoreAudioTapSource;
#[cfg(target_os = "linux")]
pub use pipewire_source::PipeWireLoopbackSource;
#[cfg(windows)]
pub use wasapi_source::WasapiLoopbackSource;

#[cfg(windows)]
pub type PlatformAudioSource = WasapiLoopbackSource;
#[cfg(target_os = "linux")]
pub type PlatformAudioSource = PipeWireLoopbackSource;
#[cfg(target_os = "macos")]
pub type PlatformAudioSource = CoreAudioTapSource;

/// Constructs the native OS audio capture source for the current compilation target.
#[must_use]
pub fn create_platform_audio_source(producer: AudioProducer) -> PlatformAudioSource {
    PlatformAudioSource::new(producer)
}

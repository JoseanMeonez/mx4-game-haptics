use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use haptics_core::engine::AudioProducer;
use haptics_core::ports::{AudioSource, AudioTarget, HapticError};
use wasapi::{
    initialize_mta, AudioCaptureClient, AudioClient, DeviceEnumerator, Direction, Handle,
    SampleType, StreamMode, WaveFormat,
};

use crate::audio::pcm::decode_f32_le_into;
use crate::audio::process_lookup::find_pid_by_executable;

const CAPTURE_SAMPLE_RATE: usize = 48_000;
const CAPTURE_CHANNELS: usize = 2;
const EVENT_WAIT_TIMEOUT_MS: u32 = 50;
const BUFFER_DURATION_HNS: i64 = 100_000;
const SCRATCH_FRAMES: usize = 2048;

/// Windows WASAPI event-driven loopback capture supporting system output and per-process targets.
pub struct WasapiLoopbackSource {
    producer: Option<AudioProducer>,
    stop_flag: Arc<AtomicBool>,
    handle: Option<JoinHandle<Option<AudioProducer>>>,
}

impl WasapiLoopbackSource {
    #[must_use]
    pub fn new(producer: AudioProducer) -> Self {
        Self {
            producer: Some(producer),
            stop_flag: Arc::new(AtomicBool::new(false)),
            handle: None,
        }
    }

    #[must_use]
    pub fn sample_rate(&self) -> f32 {
        CAPTURE_SAMPLE_RATE as f32
    }
}

impl AudioSource for WasapiLoopbackSource {
    fn start(&mut self, target: &AudioTarget) -> Result<(), HapticError> {
        self.stop();
        let mut producer = self.producer.take().ok_or_else(|| {
            HapticError::AudioUnavailable("audio producer unavailable".to_owned())
        })?;
        let target_owned = target.clone();
        let stop_flag = Arc::clone(&self.stop_flag);
        stop_flag.store(false, Ordering::Release);

        let handle = thread::Builder::new()
            .name("mx4-wasapi-loopback".to_owned())
            .spawn(move || {
                capture_supervisor(&mut producer, &target_owned, &stop_flag);
                Some(producer)
            })
            .map_err(|err| HapticError::AudioUnavailable(err.to_string()))?;
        self.handle = Some(handle);
        Ok(())
    }

    fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            if let Ok(Some(producer)) = handle.join() {
                self.producer = Some(producer);
            }
        }
    }
}

impl Drop for WasapiLoopbackSource {
    fn drop(&mut self) {
        self.stop();
    }
}

fn capture_supervisor(producer: &mut AudioProducer, target: &AudioTarget, stop: &AtomicBool) {
    let _ = initialize_mta();
    while !stop.load(Ordering::Acquire) {
        if capture_session(producer, target, stop).is_err() {
            thread::sleep(Duration::from_millis(500));
        }
    }
}

fn open_client(target: &AudioTarget) -> Result<AudioClient, HapticError> {
    match target {
        AudioTarget::SystemOutput => {
            let enumerator = DeviceEnumerator::new().map_err(map_wasapi)?;
            let device = enumerator
                .get_default_device(&Direction::Render)
                .map_err(map_wasapi)?;
            device.get_iaudioclient().map_err(map_wasapi)
        }
        AudioTarget::Process { executable } => {
            let pid = find_pid_by_executable(executable).ok_or_else(|| {
                HapticError::AudioUnavailable(format!("process not found: {executable}"))
            })?;
            AudioClient::new_application_loopback_client(pid, true).map_err(map_wasapi)
        }
    }
}

fn start_capture_client(
    target: &AudioTarget,
) -> Result<(AudioClient, Handle, AudioCaptureClient), HapticError> {
    let mut client = open_client(target)?;
    let format = WaveFormat::new(
        32,
        32,
        &SampleType::Float,
        CAPTURE_SAMPLE_RATE,
        CAPTURE_CHANNELS,
        None,
    );
    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: BUFFER_DURATION_HNS,
    };
    client
        .initialize_client(&format, &Direction::Capture, &mode)
        .map_err(map_wasapi)?;
    let event = client.set_get_eventhandle().map_err(map_wasapi)?;
    let capture = client.get_audiocaptureclient().map_err(map_wasapi)?;
    client.start_stream().map_err(map_wasapi)?;
    Ok((client, event, capture))
}

fn capture_session(
    producer: &mut AudioProducer,
    target: &AudioTarget,
    stop: &AtomicBool,
) -> Result<(), HapticError> {
    let (client, event, capture) = start_capture_client(target)?;
    let frame_bytes = CAPTURE_CHANNELS * 4;
    let mut raw = vec![0u8; SCRATCH_FRAMES * frame_bytes];
    let mut decoded = vec![0.0f32; SCRATCH_FRAMES * CAPTURE_CHANNELS];

    while !stop.load(Ordering::Acquire) {
        if event.wait_for_event(EVENT_WAIT_TIMEOUT_MS).is_err() {
            continue;
        }
        let (frames, info) = capture.read_from_device(&mut raw).map_err(map_wasapi)?;
        let count = if info.flags.silent {
            let count = (frames as usize * CAPTURE_CHANNELS).min(decoded.len());
            decoded[..count].fill(0.0);
            count
        } else {
            let valid_bytes = frames as usize * frame_bytes;
            decode_f32_le_into(&raw[..valid_bytes], &mut decoded)
        };
        let _ = producer.push_interleaved(&decoded[..count], CAPTURE_CHANNELS);
    }
    let _ = client.stop_stream();
    Ok(())
}

fn map_wasapi(err: impl core::fmt::Display) -> HapticError {
    HapticError::AudioUnavailable(err.to_string())
}

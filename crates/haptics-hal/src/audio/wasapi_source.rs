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

use crate::audio::pcm::{decode_f32_le_into, decode_i16_le_into};
use crate::audio::process_lookup::find_pid_by_executable;

const PROCESS_SAMPLE_RATE: usize = 48_000;
const PROCESS_CHANNELS: usize = 2;
const EVENT_WAIT_TIMEOUT_MS: u32 = 50;
const POLL_SLEEP_MS: u64 = 3;
const FALLBACK_PERIOD_HNS: i64 = 30_000;
const INITIAL_SCRATCH_FRAMES: usize = 2048;

#[derive(Clone, Copy)]
enum CaptureSampleFormat {
    F32,
    I16,
}

#[derive(Clone, Copy)]
struct CaptureSpec {
    channels: usize,
    frame_bytes: usize,
    sample_format: CaptureSampleFormat,
}

enum CaptureWake {
    Event(Handle),
    Poll,
}

/// Windows WASAPI loopback capture supporting native system output and per-process targets.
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
        PROCESS_SAMPLE_RATE as f32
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
            thread::sleep(Duration::from_millis(250));
        }
    }
}

fn open_system_render_client() -> Result<AudioClient, HapticError> {
    let enumerator = DeviceEnumerator::new().map_err(map_wasapi)?;
    let device = enumerator
        .get_default_device(&Direction::Render)
        .map_err(map_wasapi)?;
    device.get_iaudioclient().map_err(map_wasapi)
}

fn spec_from_format(format: &WaveFormat) -> Result<CaptureSpec, HapticError> {
    let channels = usize::from(format.get_nchannels()).max(1);
    let frame_bytes = (format.get_blockalign() as usize).max(channels * 2);
    let sample_format = match format.get_subformat().map_err(map_wasapi)? {
        SampleType::Float => CaptureSampleFormat::F32,
        SampleType::Int if format.get_bitspersample() == 16 => CaptureSampleFormat::I16,
        SampleType::Int => {
            return Err(HapticError::AudioUnavailable(format!(
                "unsupported WASAPI integer bit depth: {}",
                format.get_bitspersample()
            )));
        }
    };
    Ok(CaptureSpec {
        channels,
        frame_bytes,
        sample_format,
    })
}

fn start_system_loopback(
) -> Result<(AudioClient, CaptureWake, AudioCaptureClient, CaptureSpec), HapticError> {
    let mut client = open_system_render_client()?;
    let format = client.get_mixformat().map_err(map_wasapi)?;
    let spec = spec_from_format(&format)?;
    let (_, min_period) = client
        .get_device_period()
        .unwrap_or((100_000, FALLBACK_PERIOD_HNS));
    let event_mode = StreamMode::EventsShared {
        autoconvert: false,
        buffer_duration_hns: min_period,
    };
    if client
        .initialize_client(&format, &Direction::Capture, &event_mode)
        .is_ok()
    {
        if let Ok(event) = client.set_get_eventhandle() {
            let capture = client.get_audiocaptureclient().map_err(map_wasapi)?;
            client.start_stream().map_err(map_wasapi)?;
            return Ok((client, CaptureWake::Event(event), capture, spec));
        }
    }
    start_system_polling_loopback(&format, min_period, spec)
}

fn start_system_polling_loopback(
    format: &WaveFormat,
    min_period: i64,
    spec: CaptureSpec,
) -> Result<(AudioClient, CaptureWake, AudioCaptureClient, CaptureSpec), HapticError> {
    let mut client = open_system_render_client()?;
    let poll_mode = StreamMode::PollingShared {
        autoconvert: false,
        buffer_duration_hns: min_period,
    };
    client
        .initialize_client(format, &Direction::Capture, &poll_mode)
        .map_err(map_wasapi)?;
    let capture = client.get_audiocaptureclient().map_err(map_wasapi)?;
    client.start_stream().map_err(map_wasapi)?;
    Ok((client, CaptureWake::Poll, capture, spec))
}

fn start_process_loopback(
    executable: &str,
) -> Result<(AudioClient, CaptureWake, AudioCaptureClient, CaptureSpec), HapticError> {
    let pid = find_pid_by_executable(executable)
        .ok_or_else(|| HapticError::AudioUnavailable(format!("process not found: {executable}")))?;
    let mut client = AudioClient::new_application_loopback_client(pid, true).map_err(map_wasapi)?;
    let format = WaveFormat::new(
        32,
        32,
        &SampleType::Float,
        PROCESS_SAMPLE_RATE,
        PROCESS_CHANNELS,
        None,
    );
    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: 0,
    };
    client
        .initialize_client(&format, &Direction::Capture, &mode)
        .map_err(map_wasapi)?;
    let event = client.set_get_eventhandle().map_err(map_wasapi)?;
    let capture = client.get_audiocaptureclient().map_err(map_wasapi)?;
    client.start_stream().map_err(map_wasapi)?;
    let spec = CaptureSpec {
        channels: PROCESS_CHANNELS,
        frame_bytes: PROCESS_CHANNELS * 4,
        sample_format: CaptureSampleFormat::F32,
    };
    Ok((client, CaptureWake::Event(event), capture, spec))
}

fn start_capture_client(
    target: &AudioTarget,
) -> Result<(AudioClient, CaptureWake, AudioCaptureClient, CaptureSpec), HapticError> {
    match target {
        AudioTarget::SystemOutput => start_system_loopback(),
        AudioTarget::Process { executable } => start_process_loopback(executable),
    }
}

fn capture_session(
    producer: &mut AudioProducer,
    target: &AudioTarget,
    stop: &AtomicBool,
) -> Result<(), HapticError> {
    let (client, wake, capture, spec) = start_capture_client(target)?;
    let mut raw = vec![0u8; INITIAL_SCRATCH_FRAMES * spec.frame_bytes];
    let mut decoded = vec![0.0f32; INITIAL_SCRATCH_FRAMES * spec.channels];

    while !stop.load(Ordering::Acquire) {
        if !wait_for_audio(&wake) {
            continue;
        }
        drain_packets(&capture, producer, &mut raw, &mut decoded, spec)?;
    }
    let _ = client.stop_stream();
    Ok(())
}

fn wait_for_audio(wake: &CaptureWake) -> bool {
    match wake {
        CaptureWake::Event(event) => event.wait_for_event(EVENT_WAIT_TIMEOUT_MS).is_ok(),
        CaptureWake::Poll => {
            thread::sleep(Duration::from_millis(POLL_SLEEP_MS));
            true
        }
    }
}

fn drain_packets(
    capture: &AudioCaptureClient,
    producer: &mut AudioProducer,
    raw: &mut Vec<u8>,
    decoded: &mut Vec<f32>,
    spec: CaptureSpec,
) -> Result<(), HapticError> {
    loop {
        let next_frames = capture
            .get_next_packet_size()
            .map_err(map_wasapi)?
            .unwrap_or(0) as usize;
        if next_frames == 0 {
            break;
        }
        ensure_capacity(raw, decoded, next_frames, spec);
        let (frames, info) = capture.read_from_device(raw).map_err(map_wasapi)?;
        let frame_count = frames as usize;
        let sample_count = if info.flags.silent {
            let count = (frame_count * spec.channels).min(decoded.len());
            decoded[..count].fill(0.0);
            count
        } else {
            let valid_bytes = frame_count * spec.frame_bytes;
            decode_samples(&raw[..valid_bytes], decoded, spec.sample_format)
        };
        let _ = producer.push_interleaved(&decoded[..sample_count], spec.channels);
    }
    Ok(())
}

fn ensure_capacity(raw: &mut Vec<u8>, decoded: &mut Vec<f32>, frames: usize, spec: CaptureSpec) {
    let needed_bytes = frames * spec.frame_bytes;
    if raw.len() < needed_bytes {
        raw.resize(needed_bytes, 0);
    }
    let needed_samples = frames * spec.channels;
    if decoded.len() < needed_samples {
        decoded.resize(needed_samples, 0.0);
    }
}

fn decode_samples(bytes: &[u8], out: &mut [f32], fmt: CaptureSampleFormat) -> usize {
    match fmt {
        CaptureSampleFormat::F32 => decode_f32_le_into(bytes, out),
        CaptureSampleFormat::I16 => decode_i16_le_into(bytes, out),
    }
}

fn map_wasapi(err: impl core::fmt::Display) -> HapticError {
    HapticError::AudioUnavailable(err.to_string())
}

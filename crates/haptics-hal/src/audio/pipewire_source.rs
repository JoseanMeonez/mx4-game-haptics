use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use haptics_core::engine::AudioProducer;
use haptics_core::ports::{AudioSource, AudioTarget, HapticError};
use pipewire as pw;
use pw::properties::properties;
use pw::spa::param::audio::{AudioFormat, AudioInfoRaw};
use pw::spa::pod::serialize::PodSerializer;
use pw::spa::pod::Pod;
use pw::spa::utils::Direction;

use crate::audio::pipewire_bridge::{
    ingest_pipewire_f32_chunk, should_restart_stream, PipeWireStreamSpec,
};
use crate::audio::platform::{DEFAULT_CAPTURE_CHANNELS, DEFAULT_CAPTURE_SAMPLE_RATE};

const SCRATCH_SAMPLES: usize = 4096;
const RECONNECT_SLEEP_MS: u64 = 100;
const RECONNECT_SLEEP_SLICES: usize = 5;

/// Linux PipeWire monitor capture adapter implementing `AudioSource`.
pub struct PipeWireLoopbackSource {
    producer: Option<AudioProducer>,
    stop_flag: Arc<AtomicBool>,
    quit_tx: Option<pw::channel::Sender<()>>,
    handle: Option<JoinHandle<Option<AudioProducer>>>,
}

impl PipeWireLoopbackSource {
    #[must_use]
    pub fn new(producer: AudioProducer) -> Self {
        Self {
            producer: Some(producer),
            stop_flag: Arc::new(AtomicBool::new(false)),
            quit_tx: None,
            handle: None,
        }
    }

    #[must_use]
    pub fn sample_rate(&self) -> f32 {
        DEFAULT_CAPTURE_SAMPLE_RATE as f32
    }
}

impl AudioSource for PipeWireLoopbackSource {
    fn start(&mut self, target: &AudioTarget) -> Result<(), HapticError> {
        self.stop();
        let producer = self.producer.take().ok_or_else(|| {
            HapticError::AudioUnavailable("audio producer unavailable".to_owned())
        })?;
        let spec = PipeWireStreamSpec::from_target(target);
        let stop_flag = Arc::clone(&self.stop_flag);
        stop_flag.store(false, Ordering::Release);
        let (quit_tx, quit_rx) = pw::channel::channel::<()>();
        let shared = Arc::new(Mutex::new(Some(producer)));
        let thread_shared = Arc::clone(&shared);
        let spawned = thread::Builder::new()
            .name("mx4-pipewire-capture".to_owned())
            .spawn(move || capture_thread_main(&thread_shared, &spec, &stop_flag, quit_rx));
        match spawned {
            Ok(handle) => {
                self.quit_tx = Some(quit_tx);
                self.handle = Some(handle);
                Ok(())
            }
            Err(err) => {
                self.producer = shared.lock().ok().and_then(|mut slot| slot.take());
                Err(HapticError::AudioUnavailable(err.to_string()))
            }
        }
    }

    fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(tx) = self.quit_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.handle.take() {
            self.producer = handle.join().ok().flatten();
        }
    }
}

impl Drop for PipeWireLoopbackSource {
    fn drop(&mut self) {
        self.stop();
    }
}

fn capture_thread_main(
    shared: &Mutex<Option<AudioProducer>>,
    spec: &PipeWireStreamSpec,
    stop: &AtomicBool,
    quit_rx: pw::channel::Receiver<()>,
) -> Option<AudioProducer> {
    let mut producer = shared.lock().ok().and_then(|mut slot| slot.take())?;
    run_supervisor(&mut producer, spec, stop, quit_rx);
    Some(producer)
}

fn run_supervisor(
    producer: &mut AudioProducer,
    spec: &PipeWireStreamSpec,
    stop: &AtomicBool,
    quit_rx: pw::channel::Receiver<()>,
) {
    pw::init();
    let mut quit_rx = Some(quit_rx);
    while !stop.load(Ordering::Acquire) {
        let _ = run_session(producer, spec, &mut quit_rx);
        if !sleep_interruptible(stop) {
            break;
        }
    }
}

fn sleep_interruptible(stop: &AtomicBool) -> bool {
    for _ in 0..RECONNECT_SLEEP_SLICES {
        if stop.load(Ordering::Acquire) {
            return false;
        }
        thread::sleep(Duration::from_millis(RECONNECT_SLEEP_MS));
    }
    !stop.load(Ordering::Acquire)
}

fn run_session(
    producer: &mut AudioProducer,
    spec: &PipeWireStreamSpec,
    quit_rx: &mut Option<pw::channel::Receiver<()>>,
) -> Result<(), HapticError> {
    let mainloop = pw::main_loop::MainLoopRc::new(None).map_err(map_pw)?;
    let context = pw::context::ContextRc::new(&mainloop, None).map_err(map_pw)?;
    let core = context.connect_rc(None).map_err(map_pw)?;
    let receiver = quit_rx.take().ok_or_else(|| {
        HapticError::AudioUnavailable("PipeWire quit channel unavailable".to_owned())
    })?;
    let quit = attach_quit(receiver, &mainloop);
    let result = build_and_run_session(&core, producer, spec, &mainloop);
    *quit_rx = Some(quit.deattach());
    result
}

fn build_and_run_session(
    core: &pw::core::Core,
    producer: &mut AudioProducer,
    spec: &PipeWireStreamSpec,
    mainloop: &pw::main_loop::MainLoopRc,
) -> Result<(), HapticError> {
    let props = stream_props(spec);
    let stream =
        pw::stream::StreamBox::new(core, "mx4-game-haptics-capture", props).map_err(map_pw)?;
    let listener = register_stream_listener(&stream, producer, mainloop)?;
    let pod_bytes = encode_format_pod()?;
    connect_input(&stream, &pod_bytes)?;
    mainloop.run();
    let _ = stream.disconnect();
    drop(listener);
    drop(stream);
    Ok(())
}

fn attach_quit(
    quit_rx: pw::channel::Receiver<()>,
    mainloop: &pw::main_loop::MainLoopRc,
) -> pw::channel::AttachedReceiver<'_, ()> {
    let quit_mainloop = mainloop.clone();
    quit_rx.attach(mainloop.loop_(), move |_| quit_mainloop.quit())
}

fn stream_props(spec: &PipeWireStreamSpec) -> pw::properties::PropertiesBox {
    let mut props = properties! {
        *pw::keys::MEDIA_TYPE => "Audio",
        *pw::keys::MEDIA_CATEGORY => "Capture",
        *pw::keys::MEDIA_ROLE => "Game",
        *pw::keys::STREAM_CAPTURE_SINK => if spec.capture_sink { "true" } else { "false" },
    };
    if let Some(target) = spec.sanitized_target_object() {
        props.insert(*pw::keys::TARGET_OBJECT, target);
    }
    props
}

fn register_stream_listener(
    stream: &pw::stream::Stream,
    producer: &mut AudioProducer,
    mainloop: &pw::main_loop::MainLoopRc,
) -> Result<pw::stream::StreamListener<()>, HapticError> {
    let producer_ptr: *mut AudioProducer = producer;
    let mut scratch = vec![0.0f32; SCRATCH_SAMPLES];
    let quit_mainloop = mainloop.clone();
    let mut was_streaming = false;
    stream
        .add_local_listener::<()>()
        .state_changed(move |_stream, _user_data, _old, new| {
            let is_error = matches!(&new, pw::stream::StreamState::Error(_));
            let is_unconnected = matches!(&new, pw::stream::StreamState::Unconnected);
            if should_restart_stream(was_streaming, is_error, is_unconnected) {
                quit_mainloop.quit();
            }
            if matches!(&new, pw::stream::StreamState::Streaming) {
                was_streaming = true;
            }
        })
        .process(move |stream, _user_data| {
            process_stream_buffer(stream, producer_ptr, &mut scratch);
        })
        .register()
        .map_err(map_pw)
}

fn process_stream_buffer(
    stream: &pw::stream::Stream,
    producer_ptr: *mut AudioProducer,
    scratch: &mut [f32],
) {
    let Some(mut buffer) = stream.dequeue_buffer() else {
        return;
    };
    let Some(data) = buffer.datas_mut().first_mut() else {
        return;
    };
    let (offset, size) = {
        let chunk = data.chunk();
        (chunk.offset() as usize, chunk.size() as usize)
    };
    let Some(bytes) = data.data() else {
        return;
    };
    // SAFETY: `producer_ptr` points to the caller's `AudioProducer`, which outlives
    // the stream listener because `listener` and `stream` drop before `run_session` returns.
    let producer = unsafe { &mut *producer_ptr };
    let _ = ingest_pipewire_f32_chunk(
        bytes,
        offset,
        size,
        DEFAULT_CAPTURE_CHANNELS,
        scratch,
        producer,
    );
}

fn connect_input(stream: &pw::stream::Stream, pod_bytes: &[u8]) -> Result<(), HapticError> {
    let pod = Pod::from_bytes(pod_bytes)
        .ok_or_else(|| HapticError::AudioUnavailable("invalid PipeWire format pod".to_owned()))?;
    let mut params = [pod];
    stream
        .connect(
            Direction::Input,
            None,
            pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
            &mut params,
        )
        .map_err(map_pw)
}

fn encode_format_pod() -> Result<Vec<u8>, HapticError> {
    let mut info = AudioInfoRaw::new();
    info.set_format(AudioFormat::F32LE);
    info.set_rate(DEFAULT_CAPTURE_SAMPLE_RATE as u32);
    info.set_channels(DEFAULT_CAPTURE_CHANNELS as u32);
    let obj = pw::spa::pod::Value::Object(pw::spa::pod::Object {
        type_: pw::spa::sys::SPA_TYPE_OBJECT_Format,
        id: pw::spa::sys::SPA_PARAM_EnumFormat,
        properties: info.into(),
    });
    let (cursor, _) = PodSerializer::serialize(Cursor::new(Vec::new()), &obj).map_err(map_pw)?;
    Ok(cursor.into_inner())
}

fn map_pw(err: impl core::fmt::Debug) -> HapticError {
    HapticError::AudioUnavailable(format!("PipeWire error: {err:?}"))
}

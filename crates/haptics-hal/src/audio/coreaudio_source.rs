use core::ffi::c_void;
use core::ptr::NonNull;
use core::slice;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use haptics_core::engine::AudioProducer;
use haptics_core::ports::{AudioSource, AudioTarget, HapticError};
use objc2_core_audio::{AudioDeviceIOProc, AudioObjectID};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList, AudioTimeStamp};

use crate::audio::coreaudio_bridge::{
    ingest_coreaudio_interleaved_f32, ingest_coreaudio_planar_f32, CoreAudioTapPlan,
    TccSilenceTracker, DEFAULT_TCC_SILENCE_THRESHOLD,
};
use crate::audio::coreaudio_ffi::CoreAudioTapHandle;
use crate::audio::platform::DEFAULT_CAPTURE_SAMPLE_RATE;

struct IoProcContext {
    producer: AudioProducer,
    silence: TccSilenceTracker,
    tcc_suspected: Arc<AtomicBool>,
}

/// macOS 14.2+ CoreAudio Process Tap capture adapter implementing `AudioSource`.
pub struct CoreAudioTapSource {
    producer: Option<AudioProducer>,
    tcc_suspected: Arc<AtomicBool>,
    handle: Option<CoreAudioTapHandle>,
    context: Option<Box<IoProcContext>>,
}

impl CoreAudioTapSource {
    #[must_use]
    pub fn new(producer: AudioProducer) -> Self {
        Self {
            producer: Some(producer),
            tcc_suspected: Arc::new(AtomicBool::new(false)),
            handle: None,
            context: None,
        }
    }

    #[must_use]
    pub fn sample_rate(&self) -> f32 {
        DEFAULT_CAPTURE_SAMPLE_RATE as f32
    }

    #[must_use]
    pub fn tcc_silence_suspected(&self) -> bool {
        self.tcc_suspected.load(Ordering::Relaxed)
    }
}

impl AudioSource for CoreAudioTapSource {
    fn start(&mut self, target: &AudioTarget) -> Result<(), HapticError> {
        self.stop();
        let _plan = CoreAudioTapPlan::from_target(target);
        let producer = self.producer.take().ok_or_else(|| {
            HapticError::AudioUnavailable("audio producer unavailable".to_owned())
        })?;
        self.tcc_suspected.store(false, Ordering::Relaxed);
        let mut ctx = Box::new(IoProcContext {
            producer,
            silence: TccSilenceTracker::new(DEFAULT_TCC_SILENCE_THRESHOLD),
            tcc_suspected: Arc::clone(&self.tcc_suspected),
        });
        let raw_ctx = (&mut *ctx as *mut IoProcContext).cast::<c_void>();
        let io_proc: AudioDeviceIOProc = Some(io_proc);
        let handle = match CoreAudioTapHandle::create_global_stereo_tap(io_proc, raw_ctx) {
            Ok(handle) => handle,
            Err(err) => {
                self.producer = Some(ctx.producer);
                return Err(err);
            }
        };
        if let Err(err) = handle.start() {
            drop(handle);
            self.producer = Some(ctx.producer);
            return Err(err);
        }
        self.context = Some(ctx);
        self.handle = Some(handle);
        Ok(())
    }

    fn stop(&mut self) {
        // Drop handle first so CoreAudio stops and destroys IOProc before reclaiming context.
        drop(self.handle.take());
        if let Some(ctx) = self.context.take() {
            self.producer = Some(ctx.producer);
        }
    }
}

impl Drop for CoreAudioTapSource {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Real-time CoreAudio IOProc callback: zero heap allocations, zero locks, zero ObjC calls.
unsafe extern "C-unwind" fn io_proc(
    _device: AudioObjectID,
    _now: NonNull<AudioTimeStamp>,
    input_data: NonNull<AudioBufferList>,
    _input_time: NonNull<AudioTimeStamp>,
    _output_data: NonNull<AudioBufferList>,
    _output_time: NonNull<AudioTimeStamp>,
    client_data: *mut c_void,
) -> i32 {
    if client_data.is_null() {
        return 0;
    }
    // SAFETY: `client_data` points to a live boxed IoProcContext destroyed only after IOProc stop.
    let ctx = unsafe { &mut *client_data.cast::<IoProcContext>() };
    // SAFETY: CoreAudio passes a valid AudioBufferList for the duration of the IOProc call.
    let list = unsafe { input_data.as_ref() };
    let all_silent = process_buffer_list(list, &mut ctx.producer);
    let suspected = ctx.silence.record_callback(all_silent);
    ctx.tcc_suspected.store(suspected, Ordering::Relaxed);
    0
}

fn process_buffer_list(list: &AudioBufferList, producer: &mut AudioProducer) -> bool {
    let count = list.mNumberBuffers as usize;
    if count == 0 {
        return true;
    }
    // SAFETY: AudioBufferList contains `mNumberBuffers` contiguous AudioBuffer entries.
    let buffers = unsafe { slice::from_raw_parts(list.mBuffers.as_ptr(), count) };
    if count == 1 {
        return process_single_buffer(&buffers[0], producer);
    }
    process_planar_buffers(buffers, producer)
}

fn process_single_buffer(buf: &AudioBuffer, producer: &mut AudioProducer) -> bool {
    if buf.mData.is_null() {
        return true;
    }
    let len = buf.mDataByteSize as usize / core::mem::size_of::<f32>();
    // SAFETY: CoreAudio float buffer contains `len` readable f32 samples.
    let samples = unsafe { slice::from_raw_parts(buf.mData.cast::<f32>(), len) };
    let channels = buf.mNumberChannels.max(1) as usize;
    ingest_coreaudio_interleaved_f32(samples, channels, producer).1
}

fn process_planar_buffers(buffers: &[AudioBuffer], producer: &mut AudioProducer) -> bool {
    let mut plane_ptrs: [&[f32]; 8] = [&[]; 8];
    let mut used = 0usize;
    for buf in buffers.iter().take(plane_ptrs.len()) {
        if buf.mData.is_null() {
            continue;
        }
        let len = buf.mDataByteSize as usize / core::mem::size_of::<f32>();
        // SAFETY: CoreAudio planar buffer contains `len` readable f32 samples.
        plane_ptrs[used] = unsafe { slice::from_raw_parts(buf.mData.cast::<f32>(), len) };
        used += 1;
    }
    ingest_coreaudio_planar_f32(&plane_ptrs[..used], producer).1
}

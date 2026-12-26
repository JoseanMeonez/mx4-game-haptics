use std::sync::{Arc, OnceLock};
use std::thread::{self, Thread};

use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};

use crate::config::AtomicConfig;
use crate::dsp::DspProcessor;
use crate::ports::{Clock, HapticEvent, HapticSink};

pub const BLOCK_SIZE: usize = 128;

/// Lock-free producer handle used exclusively by the OS real-time audio callback.
pub struct AudioProducer {
    inner: HeapProd<f32>,
    waker: Arc<OnceLock<Thread>>,
}

impl AudioProducer {
    /// Mixes interleaved multi-channel samples to mono and pushes without allocating or locking.
    /// Returns the number of mono samples dropped due to ring overflow.
    pub fn push_interleaved(&mut self, samples: &[f32], channels: usize) -> usize {
        if channels == 0 {
            return 0;
        }
        let inv = 1.0 / channels as f32;
        let mut dropped = 0usize;
        for frame in samples.chunks_exact(channels) {
            let sum: f32 = frame.iter().copied().sum();
            if self.inner.try_push(sum * inv).is_err() {
                dropped += 1;
            }
        }
        self.notify_if_ready();
        dropped
    }

    /// Pushes pre-mixed mono samples without allocating or locking.
    pub fn push_mono(&mut self, samples: &[f32]) -> usize {
        let mut dropped = 0usize;
        for &sample in samples {
            if self.inner.try_push(sample).is_err() {
                dropped += 1;
            }
        }
        self.notify_if_ready();
        dropped
    }

    fn notify_if_ready(&self) {
        if self.inner.occupied_len() >= BLOCK_SIZE {
            if let Some(thread) = self.waker.get() {
                thread.unpark();
            }
        }
    }
}

/// Lock-free consumer handle owned by the DSP worker thread.
pub struct AudioConsumer {
    inner: HeapCons<f32>,
    waker: Arc<OnceLock<Thread>>,
}

impl AudioConsumer {
    /// Registers the calling thread to be woken via `Thread::unpark` when a full block is ready.
    pub fn register_current_thread(&self) {
        let _ = self.waker.set(thread::current());
    }

    #[must_use]
    pub fn available(&self) -> usize {
        self.inner.occupied_len()
    }

    pub fn pop_block(&mut self, dst: &mut [f32]) -> usize {
        self.inner.pop_slice(dst)
    }
}

#[must_use]
pub fn audio_ring(capacity_samples: usize) -> (AudioProducer, AudioConsumer) {
    let rb = HeapRb::<f32>::new(capacity_samples.max(1));
    let (prod, cons) = rb.split();
    let waker = Arc::new(OnceLock::new());
    (
        AudioProducer {
            inner: prod,
            waker: Arc::clone(&waker),
        },
        AudioConsumer { inner: cons, waker },
    )
}

/// Single-threaded DSP + HID++ dispatcher operating on fixed stack blocks.
pub struct HapticsWorker<S: HapticSink, C: Clock> {
    consumer: AudioConsumer,
    sink: S,
    config: Arc<AtomicConfig>,
    clock: C,
    dsp: DspProcessor,
    scratch: [f32; BLOCK_SIZE],
    blocks_seen: u64,
    rx_drain_cadence: u64,
}

impl<S: HapticSink, C: Clock> HapticsWorker<S, C> {
    #[must_use]
    pub fn new(
        consumer: AudioConsumer,
        sink: S,
        config: Arc<AtomicConfig>,
        clock: C,
        sample_rate: f32,
        rx_drain_cadence: u64,
    ) -> Self {
        Self {
            consumer,
            sink,
            config,
            clock,
            dsp: DspProcessor::new(sample_rate),
            scratch: [0.0; BLOCK_SIZE],
            blocks_seen: 0,
            rx_drain_cadence: rx_drain_cadence.max(1),
        }
    }

    pub fn poll_once(&mut self) -> Option<HapticEvent> {
        if self.consumer.available() < BLOCK_SIZE {
            return None;
        }
        let read = self.consumer.pop_block(&mut self.scratch);
        let params = self.config.snapshot();
        let now_ms = self.clock.now_ms();
        let event = self
            .dsp
            .process_block(&self.scratch[..read], &params, now_ms);

        self.blocks_seen += 1;
        if let Some(ev) = event {
            let _ = self.sink.play_waveform(ev.waveform_id);
        }
        if self.blocks_seen.is_multiple_of(self.rx_drain_cadence) {
            self.sink.drain_rx();
        }
        event
    }

    /// Returns true when a complete block is available in the audio ring.
    #[must_use]
    pub fn has_full_block(&self) -> bool {
        self.consumer.available() >= BLOCK_SIZE
    }

    #[must_use]
    pub fn sink(&self) -> &S {
        &self.sink
    }

    #[must_use]
    pub fn sink_mut(&mut self) -> &mut S {
        &mut self.sink
    }

    /// Replaces the active sink and returns the previous one.
    pub fn replace_sink(&mut self, sink: S) -> S {
        std::mem::replace(&mut self.sink, sink)
    }

    #[must_use]
    pub fn clock(&self) -> &C {
        &self.clock
    }
}

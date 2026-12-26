use haptics_core::engine::AudioProducer;
use haptics_core::ports::AudioTarget;

pub const DEFAULT_TCC_SILENCE_THRESHOLD: u32 = 150;
const SILENCE_EPSILON: f32 = 1.0e-7;

/// Builds the aggregate device UID distinct from the subtap UID.
#[must_use]
pub fn aggregate_device_uid(tap_uid: &str) -> String {
    format!("com.mx4-game-haptics.aggregate.{tap_uid}")
}

/// Process-tap configuration plan derived from `AudioTarget`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreAudioTapPlan {
    GlobalStereoMixdown,
    ProcessMixdown { executable: String },
}

impl CoreAudioTapPlan {
    #[must_use]
    pub fn from_target(target: &AudioTarget) -> Self {
        match target {
            AudioTarget::SystemOutput => Self::GlobalStereoMixdown,
            AudioTarget::Process { executable } => Self::ProcessMixdown {
                executable: executable.clone(),
            },
        }
    }
}

/// Detects sustained silent CoreAudio callbacks that often indicate denied TCC consent.
#[derive(Debug, Clone)]
pub struct TccSilenceTracker {
    threshold: u32,
    consecutive_silent: u32,
}

impl TccSilenceTracker {
    #[must_use]
    pub fn new(threshold: u32) -> Self {
        Self {
            threshold: threshold.max(1),
            consecutive_silent: 0,
        }
    }

    pub fn record_callback(&mut self, all_silent: bool) -> bool {
        if all_silent {
            self.consecutive_silent = self.consecutive_silent.saturating_add(1);
        } else {
            self.consecutive_silent = 0;
        }
        self.silence_suspected()
    }

    #[must_use]
    pub fn silence_suspected(&self) -> bool {
        self.consecutive_silent >= self.threshold
    }
}

/// Mixes interleaved `f32` CoreAudio samples to mono without allocating.
/// Returns `(frames_processed, all_silent)`.
pub fn ingest_coreaudio_interleaved_f32(
    samples: &[f32],
    channels: usize,
    producer: &mut AudioProducer,
) -> (usize, bool) {
    if channels == 0 {
        return (0, true);
    }
    let inv = 1.0 / channels as f32;
    let mut frames = 0usize;
    let mut all_silent = true;
    for frame in samples.chunks_exact(channels) {
        let mut sum = 0.0f32;
        for &s in frame {
            let clean = sanitize_sample(s);
            if clean.abs() > SILENCE_EPSILON {
                all_silent = false;
            }
            sum += clean;
        }
        let mono = sum * inv;
        let _ = producer.push_mono(&[mono]);
        frames += 1;
    }
    (frames, all_silent)
}

/// Mixes non-interleaved planar `f32` CoreAudio buffers to mono without allocating.
/// Returns `(frames_processed, all_silent)`.
pub fn ingest_coreaudio_planar_f32(
    planes: &[&[f32]],
    producer: &mut AudioProducer,
) -> (usize, bool) {
    if planes.is_empty() {
        return (0, true);
    }
    let frames = planes.iter().map(|p| p.len()).min().unwrap_or(0);
    let inv = 1.0 / planes.len() as f32;
    let mut all_silent = true;
    for idx in 0..frames {
        let mut sum = 0.0f32;
        for plane in planes {
            let clean = sanitize_sample(plane[idx]);
            if clean.abs() > SILENCE_EPSILON {
                all_silent = false;
            }
            sum += clean;
        }
        let _ = producer.push_mono(&[sum * inv]);
    }
    (frames, all_silent)
}

fn sanitize_sample(sample: f32) -> f32 {
    if sample.is_finite() {
        sample
    } else {
        0.0
    }
}

use haptics_core::engine::AudioProducer;
use haptics_core::ports::AudioTarget;

use crate::audio::pcm::decode_f32_le_into;

/// Stream targeting metadata translated from `AudioTarget` for PipeWire capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipeWireStreamSpec {
    pub capture_sink: bool,
    pub target_object: Option<String>,
}

impl PipeWireStreamSpec {
    #[must_use]
    pub fn from_target(target: &AudioTarget) -> Self {
        match target {
            AudioTarget::SystemOutput => Self {
                capture_sink: true,
                target_object: None,
            },
            AudioTarget::Process { executable } => Self {
                capture_sink: true,
                target_object: Some(executable.clone()),
            },
        }
    }

    #[must_use]
    pub fn sanitized_target_object(&self) -> Option<&str> {
        let target = self.target_object.as_deref()?.trim();
        if target.is_empty() || target.contains('\0') {
            None
        } else {
            Some(target)
        }
    }
}

/// Returns whether a PipeWire stream session should be torn down and rebuilt.
#[must_use]
pub fn should_restart_stream(was_streaming: bool, is_error: bool, is_unconnected: bool) -> bool {
    is_error || (was_streaming && is_unconnected)
}

/// Decodes a bounded PipeWire F32LE buffer slice and pushes mono frames without allocating.
pub fn ingest_pipewire_f32_chunk(
    bytes: &[u8],
    offset: usize,
    size: usize,
    channels: usize,
    scratch: &mut [f32],
    producer: &mut AudioProducer,
) -> usize {
    if channels == 0 || offset >= bytes.len() || scratch.is_empty() {
        return 0;
    }
    let end = offset.saturating_add(size).min(bytes.len());
    let mut cursor = offset;
    let mut pushed = 0usize;
    let usable_scratch = scratch.len() - (scratch.len() % channels);
    if usable_scratch == 0 {
        return 0;
    }
    let max_chunk_bytes = usable_scratch * 4;
    while cursor < end {
        let slice_end = cursor.saturating_add(max_chunk_bytes).min(end);
        let decoded = decode_f32_le_into(&bytes[cursor..slice_end], &mut scratch[..usable_scratch]);
        let frames = decoded / channels;
        if frames == 0 {
            break;
        }
        let _ = producer.push_interleaved(&scratch[..frames * channels], channels);
        pushed += frames;
        cursor += frames * channels * 4;
    }
    pushed
}

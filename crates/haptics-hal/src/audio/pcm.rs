/// Decodes little-endian `f32` PCM bytes into `out` without allocating.
/// Trailing partial bytes (< 4 bytes) and samples beyond `out.len()` are ignored.
pub fn decode_f32_le_into(bytes: &[u8], out: &mut [f32]) -> usize {
    let mut written = 0usize;
    for chunk in bytes.as_chunks::<4>().0 {
        if written == out.len() {
            break;
        }
        let sample = f32::from_le_bytes(*chunk);
        out[written] = if sample.is_finite() { sample } else { 0.0 };
        written += 1;
    }
    written
}

/// Decodes little-endian `i16` PCM bytes into normalized `f32` samples without allocating.
pub fn decode_i16_le_into(bytes: &[u8], out: &mut [f32]) -> usize {
    let scale = 1.0 / 32_768.0_f32;
    let mut written = 0usize;
    for chunk in bytes.as_chunks::<2>().0 {
        if written == out.len() {
            break;
        }
        let sample = i16::from_le_bytes(*chunk);
        out[written] = (f32::from(sample) * scale).clamp(-1.0, 1.0);
        written += 1;
    }
    written
}

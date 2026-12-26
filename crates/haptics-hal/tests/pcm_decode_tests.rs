use haptics_hal::audio::pcm::{decode_f32_le_into, decode_i16_le_into};

#[test]
fn decodes_f32_le_bytes_and_ignores_trailing_partial_bytes() {
    let mut raw = Vec::new();
    raw.extend_from_slice(&0.5_f32.to_le_bytes());
    raw.extend_from_slice(&(-0.25_f32).to_le_bytes());
    raw.extend_from_slice(&[0xaa, 0xbb]);

    let mut out = [0.0f32; 4];
    let count = decode_f32_le_into(&raw, &mut out);
    assert_eq!(count, 2);
    assert!((out[0] - 0.5).abs() < f32::EPSILON);
    assert!((out[1] + 0.25).abs() < f32::EPSILON);
}

#[test]
fn decodes_i16_le_bytes_and_respects_output_capacity() {
    let mut raw = Vec::new();
    raw.extend_from_slice(&i16::MAX.to_le_bytes());
    raw.extend_from_slice(&i16::MIN.to_le_bytes());
    raw.extend_from_slice(&0_i16.to_le_bytes());

    let mut out = [0.0f32; 2];
    let count = decode_i16_le_into(&raw, &mut out);
    assert_eq!(count, 2);
    assert!(out[0] > 0.99 && out[0] <= 1.0);
    assert!((out[1] + 1.0).abs() < 0.001);
}

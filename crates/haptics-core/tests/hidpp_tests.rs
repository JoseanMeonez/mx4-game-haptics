use haptics_core::hidpp::codec::{
    decode_capabilities, decode_configuration, decode_get_feature, decode_haptic_status,
    encode_get_capabilities, encode_get_configuration, encode_get_feature,
    encode_get_haptic_status, encode_play_waveform, encode_set_configuration,
};
use haptics_core::hidpp::{HapticConfig, HidppError, FEATURE_HAPTIC_FEEDBACK, LONG_REPORT_LEN};

#[test]
fn iroot_get_feature_encodes_and_decodes_slot_and_errors() {
    let req = encode_get_feature(0xff, FEATURE_HAPTIC_FEEDBACK, 0x0f);
    assert_eq!(req[0], 0x11);
    assert_eq!(req[1], 0xff);
    assert_eq!(req[2], 0x00);
    assert_eq!(req[3], 0x0f);
    assert_eq!(&req[4..6], &[0x19, 0xb0]);

    let mut resp = [0u8; LONG_REPORT_LEN];
    resp[0..5].copy_from_slice(&[0x11, 0xff, 0x00, 0x0f, 0x0b]);
    assert_eq!(decode_get_feature(&resp, FEATURE_HAPTIC_FEEDBACK), Ok(0x0b));

    resp[4] = 0x00;
    assert_eq!(
        decode_get_feature(&resp, FEATURE_HAPTIC_FEEDBACK),
        Err(HidppError::FeatureUnsupported(FEATURE_HAPTIC_FEEDBACK))
    );

    let mut err_resp = [0u8; LONG_REPORT_LEN];
    err_resp[0..6].copy_from_slice(&[0x11, 0xff, 0xff, 0x00, 0x0f, 0x02]);
    assert_eq!(
        decode_get_feature(&err_resp, FEATURE_HAPTIC_FEEDBACK),
        Err(HidppError::DeviceError(0x02))
    );
}

#[test]
fn capabilities_decode_matches_real_mx4_capture() {
    let req = encode_get_capabilities(0xff, 0x0b, 0x0f);
    assert_eq!(&req[0..4], &[0x11, 0xff, 0x0b, 0x0f]);

    let capture: [u8; LONG_REPORT_LEN] = [
        0x11, 0xff, 0x0b, 0x0f, 0x00, 0x01, 0x00, 0x3c, 0x08, 0x00, 0x7f, 0xff, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00,
    ];
    let caps = decode_capabilities(&capture).expect("valid capabilities capture");
    assert_eq!(caps.waveform_bitmask, 0x7fff);
    let ids = caps.supported_waveforms();
    assert_eq!(ids.len(), 15);
    assert!(ids.contains(&0x01));
    assert!(ids.contains(&0x04));
    assert!(!ids.contains(&0x0f));
}

#[test]
fn configuration_preserves_unknown_flags_and_encodes_set_payload() {
    let get_req = encode_get_configuration(0xff, 0x0b, 0x0f);
    assert_eq!(&get_req[0..4], &[0x11, 0xff, 0x0b, 0x1f]);

    let mut resp = [0u8; LONG_REPORT_LEN];
    resp[0..6].copy_from_slice(&[0x11, 0xff, 0x0b, 0x1f, 0x82, 0x02]);
    let cfg = decode_configuration(&resp).expect("valid config response");
    assert_eq!(
        cfg,
        HapticConfig {
            flags: 0x82,
            intensity: 0x02
        }
    );

    let updated = cfg.with_enabled_and_intensity(true, 50);
    assert_eq!(updated.flags, 0x83);
    assert_eq!(updated.intensity, 50);

    let set_req = encode_set_configuration(
        0xff,
        0x0b,
        0x0f,
        HapticConfig {
            flags: 0x01,
            intensity: 0x32,
        },
    );
    assert_eq!(&set_req[0..6], &[0x11, 0xff, 0x0b, 0x2f, 0x01, 0x32]);
}

#[test]
fn status_and_play_waveform_match_wire_contract() {
    let status_req = encode_get_haptic_status(0xff, 0x0b, 0x0f);
    assert_eq!(&status_req[0..4], &[0x11, 0xff, 0x0b, 0x3f]);

    let mut status_resp = [0u8; LONG_REPORT_LEN];
    status_resp[0..5].copy_from_slice(&[0x11, 0xff, 0x0b, 0x3f, 0x00]);
    assert!(
        decode_haptic_status(&status_resp)
            .expect("ready status")
            .ready
    );

    status_resp[4] = 0x01;
    assert!(
        !decode_haptic_status(&status_resp)
            .expect("busy status")
            .ready
    );

    let play_heavy = encode_play_waveform(0xff, 0x0b, 0x0f, 0x01);
    assert_eq!(&play_heavy[0..6], &[0x11, 0xff, 0x0b, 0x4f, 0x01, 0x00]);

    let play_light = encode_play_waveform(0xff, 0x0b, 0x0f, 0x04);
    assert_eq!(&play_light[0..6], &[0x11, 0xff, 0x0b, 0x4f, 0x04, 0x00]);
}

#[test]
fn invalid_report_length_or_id_returns_error() {
    let short = [0x11, 0xff, 0x0b, 0x0f];
    assert_eq!(
        decode_capabilities(&short),
        Err(HidppError::InvalidLength(4))
    );

    let mut wrong_id = [0u8; LONG_REPORT_LEN];
    wrong_id[0] = 0x10;
    assert_eq!(
        decode_haptic_status(&wrong_id),
        Err(HidppError::InvalidReportId(0x10))
    );
}

#[test]
fn short_error_frame_reports_device_error_before_length_check() {
    let short_error = [0x10, 0xff, 0xff, 0x0b, 0x0f, 0x05, 0x00];
    assert_eq!(
        decode_haptic_status(&short_error),
        Err(HidppError::DeviceError(0x05))
    );

    let short_plain = [0x10, 0xff, 0x0b, 0x0f];
    assert_eq!(
        decode_haptic_status(&short_plain),
        Err(HidppError::InvalidLength(4))
    );
}

use crate::hidpp::{
    HapticCapabilities, HapticConfig, HapticStatus, HidppError, LongReport, ERROR_FEATURE_SLOT,
    FN_GET_CAPABILITIES, FN_GET_CONFIGURATION, FN_GET_HAPTIC_STATUS, FN_PLAY_WAVEFORM,
    FN_SET_CONFIGURATION, LONG_REPORT_LEN, REPORT_ID_LONG,
};

#[must_use]
pub fn encode_get_feature(device_index: u8, feature_id: u16, sw_id: u8) -> LongReport {
    let mut buf = header(device_index, 0x00, 0x00, sw_id);
    let [hi, lo] = feature_id.to_be_bytes();
    buf[4] = hi;
    buf[5] = lo;
    buf
}

#[must_use]
pub fn encode_get_capabilities(device_index: u8, feature_index: u8, sw_id: u8) -> LongReport {
    header(device_index, feature_index, FN_GET_CAPABILITIES, sw_id)
}

#[must_use]
pub fn encode_get_configuration(device_index: u8, feature_index: u8, sw_id: u8) -> LongReport {
    header(device_index, feature_index, FN_GET_CONFIGURATION, sw_id)
}

#[must_use]
pub fn encode_set_configuration(
    device_index: u8,
    feature_index: u8,
    sw_id: u8,
    config: HapticConfig,
) -> LongReport {
    let mut buf = header(device_index, feature_index, FN_SET_CONFIGURATION, sw_id);
    buf[4] = config.flags;
    buf[5] = config.intensity;
    buf
}

#[must_use]
pub fn encode_get_haptic_status(device_index: u8, feature_index: u8, sw_id: u8) -> LongReport {
    header(device_index, feature_index, FN_GET_HAPTIC_STATUS, sw_id)
}

/// O(1) hot-path pulse encoder producing a 20-byte HID++ 2.0 long report on the stack.
#[must_use]
pub fn encode_play_waveform(
    device_index: u8,
    feature_index: u8,
    sw_id: u8,
    waveform_id: u8,
) -> LongReport {
    let mut buf = header(device_index, feature_index, FN_PLAY_WAVEFORM, sw_id);
    buf[4] = waveform_id;
    buf
}

pub fn decode_get_feature(report: &[u8], feature_id: u16) -> Result<u8, HidppError> {
    validate_response(report)?;
    let slot = report[4];
    if slot == 0x00 {
        return Err(HidppError::FeatureUnsupported(feature_id));
    }
    Ok(slot)
}

pub fn decode_capabilities(report: &[u8]) -> Result<HapticCapabilities, HidppError> {
    validate_response(report)?;
    let waveform_bitmask = u16::from_be_bytes([report[10], report[11]]);
    Ok(HapticCapabilities { waveform_bitmask })
}

pub fn decode_configuration(report: &[u8]) -> Result<HapticConfig, HidppError> {
    validate_response(report)?;
    Ok(HapticConfig {
        flags: report[4],
        intensity: report[5],
    })
}

pub fn decode_haptic_status(report: &[u8]) -> Result<HapticStatus, HidppError> {
    validate_response(report)?;
    let raw_status = report[4];
    Ok(HapticStatus {
        ready: raw_status == 0x00,
        raw_status,
    })
}

fn header(device_index: u8, feature_index: u8, function_id: u8, sw_id: u8) -> LongReport {
    let mut buf = [0u8; LONG_REPORT_LEN];
    buf[0] = REPORT_ID_LONG;
    buf[1] = device_index;
    buf[2] = feature_index;
    buf[3] = (function_id << 4) | (sw_id & 0x0f);
    buf
}

fn validate_response(report: &[u8]) -> Result<(), HidppError> {
    if report.len() >= 7 && report[0] == 0x10 && report[2] == ERROR_FEATURE_SLOT {
        return Err(HidppError::DeviceError(report[5]));
    }
    if report.len() < LONG_REPORT_LEN {
        return Err(HidppError::InvalidLength(report.len()));
    }
    if report[0] != REPORT_ID_LONG {
        return Err(HidppError::InvalidReportId(report[0]));
    }
    if report[2] == ERROR_FEATURE_SLOT {
        return Err(HidppError::DeviceError(report[5]));
    }
    Ok(())
}

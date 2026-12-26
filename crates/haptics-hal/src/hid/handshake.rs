use haptics_core::hidpp::codec::{
    decode_capabilities, decode_configuration, decode_get_feature, decode_haptic_status,
    encode_get_capabilities, encode_get_configuration, encode_get_feature,
    encode_get_haptic_status,
};
use haptics_core::hidpp::{
    HapticCapabilities, HapticConfig, HapticStatus, HidppError, LongReport, DEFAULT_SW_ID,
    ERROR_FEATURE_SLOT, FEATURE_HAPTIC_FEEDBACK, FN_GET_CAPABILITIES, FN_GET_CONFIGURATION,
    FN_GET_HAPTIC_STATUS, REPORT_ID_LONG,
};
use haptics_core::ports::{HapticError, TransportKind};

use crate::hid::{HidTransport, HidppMx4Sink};

pub const BOLT_DEVICE_INDICES: &[u8] = &[0x01, 0x02, 0x03, 0x04, 0x05, 0x06];
const BOLT_PROBE_TIMEOUT_MS: i32 = 200;
const BLE_PROBE_TIMEOUT_MS: i32 = 500;
const MAX_SKIPPED_FRAMES: usize = 16;
const BACKOFF_STEPS_MS: [u64; 3] = [1_000, 2_000, 5_000];
const REPORT_ID_SHORT: u8 = 0x10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mx4Session {
    pub transport_kind: TransportKind,
    pub device_index: u8,
    pub feature_index: u8,
    pub capabilities: HapticCapabilities,
    pub config: HapticConfig,
    pub status: HapticStatus,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BackoffSchedule {
    attempt: usize,
}

impl BackoffSchedule {
    #[must_use]
    pub fn new() -> Self {
        Self { attempt: 0 }
    }

    pub fn next_delay_ms(&mut self) -> u64 {
        let idx = self.attempt.min(BACKOFF_STEPS_MS.len() - 1);
        self.attempt = self.attempt.saturating_add(1);
        BACKOFF_STEPS_MS[idx]
    }

    pub fn reset(&mut self) {
        self.attempt = 0;
    }
}

/// Probes candidate device indices over `transport` for HID++ `0x19b0` (`hapticFeedback`).
pub fn probe_mx4<T: HidTransport>(
    mut transport: T,
) -> Result<(HidppMx4Sink<T>, Mx4Session), HapticError> {
    let candidates = transport.candidate_device_indices();
    for &dev_idx in candidates {
        if let Some(session) = try_probe_slot(&mut transport, dev_idx)? {
            return Ok((HidppMx4Sink::new(transport, session), session));
        }
    }
    Err(HapticError::Disconnected)
}

fn try_probe_slot<T: HidTransport>(
    transport: &mut T,
    dev_idx: u8,
) -> Result<Option<Mx4Session>, HapticError> {
    let req = encode_get_feature(dev_idx, FEATURE_HAPTIC_FEEDBACK, DEFAULT_SW_ID);
    let resp = match transact(transport, &req, dev_idx, 0x00, 0x00) {
        Ok(resp) => resp,
        Err(HapticError::Disconnected) => return Ok(None),
        Err(err) => return Err(err),
    };
    let feat_idx = match decode_get_feature(&resp, FEATURE_HAPTIC_FEEDBACK) {
        Ok(idx) => idx,
        Err(HidppError::FeatureUnsupported(_) | HidppError::DeviceError(_)) => return Ok(None),
        Err(err) => return Err(map_hidpp_err(err)),
    };
    let caps_req = encode_get_capabilities(dev_idx, feat_idx, DEFAULT_SW_ID);
    let caps_resp = transact(transport, &caps_req, dev_idx, feat_idx, FN_GET_CAPABILITIES)?;
    let capabilities = decode_capabilities(&caps_resp).map_err(map_hidpp_err)?;

    let cfg_req = encode_get_configuration(dev_idx, feat_idx, DEFAULT_SW_ID);
    let cfg_resp = transact(transport, &cfg_req, dev_idx, feat_idx, FN_GET_CONFIGURATION)?;
    let config = decode_configuration(&cfg_resp).map_err(map_hidpp_err)?;

    let st_req = encode_get_haptic_status(dev_idx, feat_idx, DEFAULT_SW_ID);
    let st_resp = transact(transport, &st_req, dev_idx, feat_idx, FN_GET_HAPTIC_STATUS)?;
    let status = decode_haptic_status(&st_resp).map_err(map_hidpp_err)?;

    Ok(Some(Mx4Session {
        transport_kind: transport.transport_kind(),
        device_index: dev_idx,
        feature_index: feat_idx,
        capabilities,
        config,
        status,
    }))
}

fn transact<T: HidTransport>(
    transport: &mut T,
    req: &LongReport,
    dev_idx: u8,
    feat_idx: u8,
    fn_id: u8,
) -> Result<LongReport, HapticError> {
    let kind = transport.transport_kind();
    let timeout_ms = probe_timeout_ms(kind);
    let attempts = max_transact_attempts(kind);
    let expected_fn_sw = (fn_id << 4) | (DEFAULT_SW_ID & 0x0f);

    for _ in 0..attempts {
        transport.write_report(req)?;
        if let Some(resp) =
            read_matching_response(transport, timeout_ms, dev_idx, feat_idx, expected_fn_sw)?
        {
            return Ok(resp);
        }
    }
    Err(HapticError::Disconnected)
}

fn read_matching_response<T: HidTransport>(
    transport: &mut T,
    timeout_ms: i32,
    dev_idx: u8,
    feat_idx: u8,
    expected_fn_sw: u8,
) -> Result<Option<LongReport>, HapticError> {
    for _ in 0..MAX_SKIPPED_FRAMES {
        let Some(resp) = transport.read_report(timeout_ms)? else {
            return Ok(None);
        };
        if matches_response(&resp, dev_idx, feat_idx, expected_fn_sw) {
            return Ok(Some(resp));
        }
    }
    Err(HapticError::DeviceIo(
        "no matching HID++ response".to_owned(),
    ))
}

fn probe_timeout_ms(kind: TransportKind) -> i32 {
    match kind {
        TransportKind::LogiBolt => BOLT_PROBE_TIMEOUT_MS,
        TransportKind::BluetoothLe => BLE_PROBE_TIMEOUT_MS,
    }
}

fn max_transact_attempts(kind: TransportKind) -> usize {
    match kind {
        TransportKind::LogiBolt => 1,
        TransportKind::BluetoothLe => 2,
    }
}

fn matches_response(resp: &LongReport, dev_idx: u8, feat_idx: u8, fn_sw: u8) -> bool {
    if resp[1] != dev_idx {
        return false;
    }
    let is_error = resp[2] == ERROR_FEATURE_SLOT && resp[3] == feat_idx && resp[4] == fn_sw;
    let is_long_reply = resp[0] == REPORT_ID_LONG && resp[2] == feat_idx && resp[3] == fn_sw;
    let valid_error_id = resp[0] == REPORT_ID_LONG || resp[0] == REPORT_ID_SHORT;
    is_long_reply || (valid_error_id && is_error)
}

fn map_hidpp_err(err: HidppError) -> HapticError {
    HapticError::DeviceIo(err.to_string())
}

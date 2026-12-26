use hidapi::{HidApi, HidDevice, HidError};

use haptics_core::hidpp::{LongReport, LONG_REPORT_LEN};
use haptics_core::ports::{HapticError, TransportKind};

use crate::hid::{probe_mx4, HidTransport, HidppMx4Sink, Mx4Session, BOLT_DEVICE_INDICES};

pub const LOGITECH_VID: u16 = 0x046d;
pub const LOGI_BOLT_PID: u16 = 0xc548;
pub const USAGE_PAGE_HIDPP_LONG: u16 = 0xff00;
pub const USAGE_PAGE_HIDPP_ALT: u16 = 0xff43;

#[must_use]
pub fn is_hidpp_candidate(vendor_id: u16, usage_page: u16) -> bool {
    vendor_id == LOGITECH_VID
        && (usage_page == USAGE_PAGE_HIDPP_LONG || usage_page == USAGE_PAGE_HIDPP_ALT)
}

#[must_use]
pub fn classify_transport(product_id: u16) -> TransportKind {
    if product_id == LOGI_BOLT_PID {
        TransportKind::LogiBolt
    } else {
        TransportKind::BluetoothLe
    }
}

/// Concrete Raw HID transport backed by `hidapi` (`windows-native` on Windows).
pub struct HidapiTransport {
    device: HidDevice,
    kind: TransportKind,
}

impl HidapiTransport {
    pub fn open_candidates() -> Result<Vec<Self>, HapticError> {
        let api = HidApi::new().map_err(|err| map_open_error(&err))?;
        let mut out = Vec::new();
        let mut last_err = None;
        for info in api.device_list() {
            if !is_hidpp_candidate(info.vendor_id(), info.usage_page()) {
                continue;
            }
            match info.open_device(&api) {
                Ok(device) => out.push(Self {
                    device,
                    kind: classify_transport(info.product_id()),
                }),
                Err(err) => last_err = Some(map_open_error(&err)),
            }
        }
        if out.is_empty() {
            return Err(last_err.unwrap_or(HapticError::Disconnected));
        }
        Ok(out)
    }
}

impl HidTransport for HidapiTransport {
    fn write_report(&mut self, report: &LongReport) -> Result<(), HapticError> {
        let written = self
            .device
            .write(report)
            .map_err(|err| HapticError::DeviceIo(err.to_string()))?;
        // hidapi 2.6.7 windows-native returns Ok(0) when WriteFile completes
        // synchronously; real write failures surface as Err.
        #[cfg(not(windows))]
        if written == 0 {
            return Err(HapticError::Disconnected);
        }
        #[cfg(windows)]
        let _ = written;
        Ok(())
    }

    fn read_report(&mut self, timeout_ms: i32) -> Result<Option<LongReport>, HapticError> {
        let mut buf = [0u8; LONG_REPORT_LEN];
        let read = self
            .device
            .read_timeout(&mut buf, timeout_ms)
            .map_err(|err| HapticError::DeviceIo(err.to_string()))?;
        if read == 0 {
            return Ok(None);
        }
        Ok(Some(buf))
    }

    fn transport_kind(&self) -> TransportKind {
        self.kind
    }

    fn candidate_device_indices(&self) -> &'static [u8] {
        match self.kind {
            TransportKind::LogiBolt => BOLT_DEVICE_INDICES,
            TransportKind::BluetoothLe => &[0xff],
        }
    }
}

/// Enumerates Logitech HID++ interfaces and opens the first responding MX Master 4.
pub fn open_mx4_sink() -> Result<(HidppMx4Sink<HidapiTransport>, Mx4Session), HapticError> {
    let candidates = HidapiTransport::open_candidates()?;
    let mut last_err = HapticError::Disconnected;
    for transport in candidates {
        match probe_mx4(transport) {
            Ok(pair) => return Ok(pair),
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

fn map_open_error(err: &HidError) -> HapticError {
    let msg = err.to_string();
    let lower = msg.to_lowercase();
    if lower.contains("permission") || lower.contains("access") || lower.contains("denied") {
        return HapticError::PermissionDenied(permission_hint(&msg));
    }
    HapticError::DeviceIo(msg)
}

#[cfg(target_os = "linux")]
fn permission_hint(msg: &str) -> String {
    format!("{msg} (add a udev rule with TAG+=\"uaccess\" for Logitech VID 0x046d on hidraw*)")
}

#[cfg(target_os = "windows")]
fn permission_hint(msg: &str) -> String {
    format!("{msg} (close Logi Options+ if it holds exclusive access to the HID++ node)")
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn permission_hint(msg: &str) -> String {
    msg.to_owned()
}

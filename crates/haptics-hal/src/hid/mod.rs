mod handshake;
mod hidapi_transport;
mod sink;

use haptics_core::hidpp::LongReport;
use haptics_core::ports::{HapticError, TransportKind};

pub use handshake::{probe_mx4, BackoffSchedule, Mx4Session, BOLT_DEVICE_INDICES};
pub use hidapi_transport::{
    classify_transport, is_hidpp_candidate, open_mx4_sink, HidapiTransport, LOGITECH_VID,
    LOGI_BOLT_PID, USAGE_PAGE_HIDPP_ALT, USAGE_PAGE_HIDPP_LONG,
};
pub use sink::HidppMx4Sink;

/// Raw HID transport abstraction decoupling HID++ protocol orchestration from `hidapi`.
pub trait HidTransport {
    fn write_report(&mut self, report: &LongReport) -> Result<(), HapticError>;
    fn read_report(&mut self, timeout_ms: i32) -> Result<Option<LongReport>, HapticError>;
    fn transport_kind(&self) -> TransportKind;
    fn candidate_device_indices(&self) -> &'static [u8];
}

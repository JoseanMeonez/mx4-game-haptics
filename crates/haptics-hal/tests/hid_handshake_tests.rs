use std::collections::VecDeque;

use haptics_core::hidpp::{
    DEFAULT_SW_ID, FEATURE_HAPTIC_FEEDBACK, FEATURE_IROOT, LONG_REPORT_LEN, REPORT_ID_LONG,
};
use haptics_core::ports::{ConnectionState, HapticError, HapticSink, TransportKind};
use haptics_hal::hid::{
    probe_mx4, BackoffSchedule, HidTransport, HidppMx4Sink, BOLT_DEVICE_INDICES,
};

struct FakeTransport {
    kind: TransportKind,
    written: Vec<[u8; LONG_REPORT_LEN]>,
    rx_queue: VecDeque<[u8; LONG_REPORT_LEN]>,
    fail_writes: bool,
    silent_devices: Vec<u8>,
    rx_timeouts: usize,
}

impl FakeTransport {
    fn new(kind: TransportKind, rx_items: Vec<[u8; LONG_REPORT_LEN]>) -> Self {
        Self {
            kind,
            written: Vec::new(),
            rx_queue: rx_items.into(),
            fail_writes: false,
            silent_devices: Vec::new(),
            rx_timeouts: 0,
        }
    }
}

impl HidTransport for FakeTransport {
    fn write_report(&mut self, report: &[u8; LONG_REPORT_LEN]) -> Result<(), HapticError> {
        if self.fail_writes {
            return Err(HapticError::DeviceIo("simulated disconnect".to_owned()));
        }
        self.written.push(*report);
        Ok(())
    }

    fn read_report(
        &mut self,
        _timeout_ms: i32,
    ) -> Result<Option<[u8; LONG_REPORT_LEN]>, HapticError> {
        let last_dev = self.written.last().map(|report| report[1]);
        if last_dev.is_some_and(|dev| self.silent_devices.contains(&dev)) {
            return Ok(None);
        }
        if self.rx_timeouts > 0 {
            self.rx_timeouts -= 1;
            return Ok(None);
        }
        Ok(self.rx_queue.pop_front())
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

fn frame(dev: u8, feat: u8, fn_sw: u8, params: &[u8]) -> [u8; LONG_REPORT_LEN] {
    let mut buf = [0u8; LONG_REPORT_LEN];
    buf[0] = REPORT_ID_LONG;
    buf[1] = dev;
    buf[2] = feat;
    buf[3] = fn_sw;
    buf[4..4 + params.len()].copy_from_slice(params);
    buf
}

#[test]
fn bolt_probe_skips_empty_slot_filters_noise_and_preserves_flags() {
    let noise = frame(0x02, 0x05, 0x01, &[0xaa]);
    let slot1_unsupported = frame(0x01, 0x00, DEFAULT_SW_ID, &[0x00]);
    let slot2_found = frame(0x02, 0x00, DEFAULT_SW_ID, &[0x0b]);
    let caps = frame(
        0x02,
        0x0b,
        DEFAULT_SW_ID,
        &[0x00, 0x01, 0x00, 0x3c, 0x08, 0x00, 0x7f, 0xff],
    );
    let cfg = frame(0x02, 0x0b, 0x10 | DEFAULT_SW_ID, &[0x82, 0x20]);
    let status = frame(0x02, 0x0b, 0x30 | DEFAULT_SW_ID, &[0x00]);

    let transport = FakeTransport::new(
        TransportKind::LogiBolt,
        vec![slot1_unsupported, noise, slot2_found, caps, cfg, status],
    );
    let (mut sink, session) = probe_mx4(transport).expect("MX4 should be discovered on slot 2");

    assert_eq!(session.device_index, 0x02);
    assert_eq!(session.feature_index, 0x0b);
    assert_eq!(session.capabilities.waveform_bitmask, 0x7fff);
    assert_eq!(session.config.flags, 0x82);
    assert!(session.status.ready);

    assert!(sink.set_device_config(true, 60).is_ok());
    let last_write = sink
        .transport()
        .written
        .last()
        .expect("set_configuration write");
    assert_eq!(&last_write[0..6], &[0x11, 0x02, 0x0b, 0x2f, 0x83, 60]);
    assert_eq!(FEATURE_IROOT, 0x0000);
    assert_eq!(FEATURE_HAPTIC_FEEDBACK, 0x19b0);
}

#[test]
fn play_and_write_error_transition_sink_cleanly_without_panic() {
    let mut transport = FakeTransport::new(TransportKind::BluetoothLe, Vec::new());
    let found = frame(0xff, 0x00, DEFAULT_SW_ID, &[0x0b]);
    let caps = frame(
        0xff,
        0x0b,
        DEFAULT_SW_ID,
        &[0x00, 0x01, 0x00, 0x3c, 0x08, 0x00, 0x7f, 0xff],
    );
    let cfg = frame(0xff, 0x0b, 0x10 | DEFAULT_SW_ID, &[0x01, 0x50]);
    let status = frame(0xff, 0x0b, 0x30 | DEFAULT_SW_ID, &[0x00]);
    transport.rx_queue = vec![found, caps, cfg, status].into();

    let (mut sink, session) = probe_mx4(transport).expect("BLE probe");
    assert!(sink.play_waveform(4).is_ok());
    assert_eq!(
        &sink.transport().written.last().expect("play write")[0..6],
        &[0x11, 0xff, 0x0b, 0x4f, 0x04, 0x00]
    );

    let mut disconnected = HidppMx4Sink::new(
        FakeTransport {
            kind: TransportKind::BluetoothLe,
            written: Vec::new(),
            rx_queue: VecDeque::new(),
            fail_writes: true,
            silent_devices: Vec::new(),
            rx_timeouts: 0,
        },
        session,
    );
    assert!(matches!(
        disconnected.play_waveform(1),
        Err(HapticError::DeviceIo(_))
    ));
    assert_eq!(
        disconnected.connection_state(),
        ConnectionState::Disconnected
    );
}

#[test]
fn backoff_schedule_steps_1s_2s_5s_and_resets() {
    let mut backoff = BackoffSchedule::new();
    assert_eq!(backoff.next_delay_ms(), 1_000);
    assert_eq!(backoff.next_delay_ms(), 2_000);
    assert_eq!(backoff.next_delay_ms(), 5_000);
    assert_eq!(backoff.next_delay_ms(), 5_000);
    backoff.reset();
    assert_eq!(backoff.next_delay_ms(), 1_000);
}

#[test]
fn bolt_probe_skips_sleeping_slot_timeout_and_finds_next_slot() {
    let slot2_found = frame(0x02, 0x00, DEFAULT_SW_ID, &[0x0b]);
    let caps = frame(
        0x02,
        0x0b,
        DEFAULT_SW_ID,
        &[0x00, 0x01, 0x00, 0x3c, 0x08, 0x00, 0x7f, 0xff],
    );
    let cfg = frame(0x02, 0x0b, 0x10 | DEFAULT_SW_ID, &[0x82, 0x20]);
    let status = frame(0x02, 0x0b, 0x30 | DEFAULT_SW_ID, &[0x00]);

    let mut transport = FakeTransport::new(
        TransportKind::LogiBolt,
        vec![slot2_found, caps, cfg, status],
    );
    transport.silent_devices = vec![0x01];
    let (_sink, session) =
        probe_mx4(transport).expect("slot timeout must not abort discovery of later slots");
    assert_eq!(session.device_index, 0x02);
    assert_eq!(session.feature_index, 0x0b);
}

#[test]
fn short_0x10_non_error_frame_is_ignored_for_long_reply() {
    let mut stray_short = frame(0x01, 0x00, DEFAULT_SW_ID, &[0xfe]);
    stray_short[0] = 0x10;
    let slot1_unsupported = frame(0x01, 0x00, DEFAULT_SW_ID, &[0x00]);
    let slot2_found = frame(0x02, 0x00, DEFAULT_SW_ID, &[0x0b]);
    let caps = frame(
        0x02,
        0x0b,
        DEFAULT_SW_ID,
        &[0x00, 0x01, 0x00, 0x3c, 0x08, 0x00, 0x7f, 0xff],
    );
    let cfg = frame(0x02, 0x0b, 0x10 | DEFAULT_SW_ID, &[0x82, 0x20]);
    let status = frame(0x02, 0x0b, 0x30 | DEFAULT_SW_ID, &[0x00]);

    let transport = FakeTransport::new(
        TransportKind::LogiBolt,
        vec![
            stray_short,
            slot1_unsupported,
            slot2_found,
            caps,
            cfg,
            status,
        ],
    );
    let (_sink, session) =
        probe_mx4(transport).expect("short 0x10 non-error frame must be skipped");
    assert_eq!(session.device_index, 0x02);
    assert_eq!(session.feature_index, 0x0b);
}

#[test]
fn discovery_filters_logitech_hidpp_usage_pages_and_classifies_transport() {
    use haptics_hal::hid::{classify_transport, is_hidpp_candidate};

    assert!(is_hidpp_candidate(0x046d, 0xff00));
    assert!(is_hidpp_candidate(0x046d, 0xff43));
    assert!(!is_hidpp_candidate(0x046d, 0x0001));
    assert!(!is_hidpp_candidate(0x1234, 0xff00));

    assert_eq!(classify_transport(0xc548), TransportKind::LogiBolt);
    assert_eq!(classify_transport(0xb042), TransportKind::BluetoothLe);
}

#[test]
fn ble_probe_retries_once_after_idle_wakeup_timeout() {
    let found = frame(0xff, 0x00, DEFAULT_SW_ID, &[0x0b]);
    let caps = frame(
        0xff,
        0x0b,
        DEFAULT_SW_ID,
        &[0x00, 0x01, 0x00, 0x3c, 0x08, 0x00, 0x7f, 0xff],
    );
    let cfg = frame(0xff, 0x0b, 0x10 | DEFAULT_SW_ID, &[0x01, 0x3c]);
    let status = frame(0xff, 0x0b, 0x30 | DEFAULT_SW_ID, &[0x00]);

    let mut transport =
        FakeTransport::new(TransportKind::BluetoothLe, vec![found, caps, cfg, status]);
    transport.rx_timeouts = 1;

    let (sink, session) =
        probe_mx4(transport).expect("BLE probe must retry once after idle wake-up timeout");
    assert_eq!(session.device_index, 0xff);
    assert_eq!(session.feature_index, 0x0b);
    assert_eq!(sink.transport().written.len(), 5);
}

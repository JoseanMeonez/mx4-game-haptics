use haptics_core::hidpp::codec::{encode_play_waveform, encode_set_configuration};
use haptics_core::hidpp::DEFAULT_SW_ID;
use haptics_core::ports::{ConnectionState, HapticError, HapticSink};

use crate::hid::{HidTransport, Mx4Session};

const MAX_DRAIN_FRAMES: usize = 8;

/// Direct HID++ 2.0 `0x19b0` haptic sink backed by any `HidTransport`.
pub struct HidppMx4Sink<T: HidTransport> {
    transport: T,
    session: Mx4Session,
    state: ConnectionState,
}

impl<T: HidTransport> HidppMx4Sink<T> {
    #[must_use]
    pub fn new(transport: T, session: Mx4Session) -> Self {
        Self {
            transport,
            session,
            state: ConnectionState::Connected(session.transport_kind),
        }
    }

    #[must_use]
    pub fn session(&self) -> Mx4Session {
        self.session
    }

    #[must_use]
    pub fn transport(&self) -> &T {
        &self.transport
    }

    fn record_io_result(&mut self, res: Result<(), HapticError>) -> Result<(), HapticError> {
        if let Err(err) = res {
            self.state = ConnectionState::Disconnected;
            return Err(err);
        }
        Ok(())
    }
}

impl<T: HidTransport> HapticSink for HidppMx4Sink<T> {
    fn play_waveform(&mut self, waveform_id: u8) -> Result<(), HapticError> {
        if self.state == ConnectionState::Disconnected {
            return Err(HapticError::Disconnected);
        }
        let report = encode_play_waveform(
            self.session.device_index,
            self.session.feature_index,
            DEFAULT_SW_ID,
            waveform_id,
        );
        let res = self.transport.write_report(&report);
        self.record_io_result(res)
    }

    fn drain_rx(&mut self) {
        if self.state == ConnectionState::Disconnected {
            return;
        }
        for _ in 0..MAX_DRAIN_FRAMES {
            match self.transport.read_report(0) {
                Ok(Some(_)) => {}
                Ok(None) => break,
                Err(_) => {
                    self.state = ConnectionState::Disconnected;
                    break;
                }
            }
        }
    }

    fn set_device_config(&mut self, enabled: bool, intensity: u8) -> Result<(), HapticError> {
        if self.state == ConnectionState::Disconnected {
            return Err(HapticError::Disconnected);
        }
        let updated = self
            .session
            .config
            .with_enabled_and_intensity(enabled, intensity);
        let report = encode_set_configuration(
            self.session.device_index,
            self.session.feature_index,
            DEFAULT_SW_ID,
            updated,
        );
        let res = self.transport.write_report(&report);
        self.record_io_result(res)?;
        self.session.config = updated;
        Ok(())
    }

    fn connection_state(&self) -> ConnectionState {
        self.state
    }
}

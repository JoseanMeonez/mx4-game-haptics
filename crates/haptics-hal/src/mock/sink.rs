use haptics_core::ports::{ConnectionState, HapticError, HapticSink, TransportKind};

/// Deterministic in-memory `HapticSink` for integration tests and benchmarks.
#[derive(Debug, Clone)]
pub struct MockHapticSink {
    state: ConnectionState,
    default_transport: TransportKind,
    played: Vec<u8>,
    drain_count: usize,
    last_config: Option<(bool, u8)>,
}

impl MockHapticSink {
    #[must_use]
    pub fn connected(transport: TransportKind) -> Self {
        Self {
            state: ConnectionState::Connected(transport),
            default_transport: transport,
            played: Vec::new(),
            drain_count: 0,
            last_config: None,
        }
    }

    pub fn set_connected(&mut self, connected: bool) {
        self.state = if connected {
            ConnectionState::Connected(self.default_transport)
        } else {
            ConnectionState::Disconnected
        };
    }

    #[must_use]
    pub fn played(&self) -> &[u8] {
        &self.played
    }

    #[must_use]
    pub fn drain_count(&self) -> usize {
        self.drain_count
    }

    #[must_use]
    pub fn last_config(&self) -> Option<(bool, u8)> {
        self.last_config
    }
}

impl HapticSink for MockHapticSink {
    fn play_waveform(&mut self, waveform_id: u8) -> Result<(), HapticError> {
        if self.state == ConnectionState::Disconnected {
            return Err(HapticError::Disconnected);
        }
        self.played.push(waveform_id);
        Ok(())
    }

    fn drain_rx(&mut self) {
        self.drain_count += 1;
    }

    fn set_device_config(&mut self, enabled: bool, intensity: u8) -> Result<(), HapticError> {
        if self.state == ConnectionState::Disconnected {
            return Err(HapticError::Disconnected);
        }
        self.last_config = Some((enabled, intensity));
        Ok(())
    }

    fn connection_state(&self) -> ConnectionState {
        self.state
    }
}

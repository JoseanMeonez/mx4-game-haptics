use haptics_core::config::{AtomicConfig, CharacterParams, DspParams};

#[test]
fn default_params_match_spec_baseline() {
    let params = DspParams::default();
    assert!(params.enabled);
    assert!((params.lowpass_hz - 130.0).abs() < f32::EPSILON);
    assert!((params.threshold - 0.03).abs() < f32::EPSILON);
    assert!((params.heavy_threshold_multiplier - 1.75).abs() < f32::EPSILON);
    assert_eq!(params.cooldown_ms, 40);
    assert_eq!(params.intensity, 80);
    assert_eq!(params.light_waveform_id, 4);
    assert_eq!(params.heavy_waveform_id, 1);
}

#[test]
fn clamped_bounds_enforce_valid_ranges() {
    let extreme_low = DspParams {
        enabled: true,
        lowpass_hz: 5.0,
        threshold: 0.0,
        heavy_threshold_multiplier: 0.5,
        cooldown_ms: 4,
        intensity: 0,
        light_waveform_id: 4,
        heavy_waveform_id: 1,
        character: Default::default(),
    }
    .clamped();
    assert_eq!(extreme_low.lowpass_hz, 30.0);
    assert_eq!(extreme_low.threshold, 0.001);
    assert_eq!(extreme_low.heavy_threshold_multiplier, 1.0);
    assert_eq!(extreme_low.cooldown_ms, 16);

    let extreme_high = DspParams {
        enabled: false,
        lowpass_hz: 400.0,
        threshold: 5.0,
        heavy_threshold_multiplier: 25.0,
        cooldown_ms: 999,
        intensity: 200,
        light_waveform_id: 4,
        heavy_waveform_id: 1,
        character: Default::default(),
    }
    .clamped();
    assert_eq!(extreme_high.lowpass_hz, 160.0);
    assert_eq!(extreme_high.threshold, 1.0);
    assert_eq!(extreme_high.heavy_threshold_multiplier, 10.0);
    assert_eq!(extreme_high.cooldown_ms, 500);
    assert_eq!(extreme_high.intensity, 100);
}

#[test]
fn clamped_bounds_guard_nan() {
    let nan_params = DspParams {
        lowpass_hz: f32::NAN,
        threshold: f32::NAN,
        heavy_threshold_multiplier: f32::NAN,
        ..DspParams::default()
    }
    .clamped();
    assert_eq!(nan_params.lowpass_hz, 130.0);
    assert_eq!(nan_params.threshold, 0.03);
    assert_eq!(nan_params.heavy_threshold_multiplier, 1.75);
}

#[test]
fn character_params_clamp_ratios_and_hold_bounds() {
    let c = CharacterParams {
        sharp_max_ratio: f32::NAN,
        sustain_min_ratio: 5.0,
        tail_sustain_ratio: -1.0,
        tail_hold_ms: 9_999,
        sustain_lockout_ms: 9_999,
        ..CharacterParams::default()
    };
    let clamped = c.clamped();
    assert_eq!(clamped.sharp_max_ratio, 0.30);
    assert_eq!(clamped.sustain_min_ratio, 1.0);
    assert_eq!(clamped.tail_sustain_ratio, 0.0);
    assert_eq!(clamped.tail_hold_ms, 250);
    assert_eq!(clamped.sustain_lockout_ms, 2_000);
    let low = CharacterParams {
        tail_hold_ms: 1,
        ..CharacterParams::default()
    }
    .clamped();
    assert_eq!(low.tail_hold_ms, 5);
}

#[test]
fn atomic_config_flags_hardware_sync_only_for_enabled_or_intensity() {
    let cfg = AtomicConfig::new(DspParams::default());

    let dsp_only = DspParams {
        lowpass_hz: 140.0,
        threshold: 0.18,
        cooldown_ms: 18,
        ..DspParams::default()
    };
    let change = cfg.update(dsp_only);
    assert!(!change.hardware_config_changed);
    assert_eq!(cfg.snapshot().lowpass_hz, 140.0);
    assert_eq!(cfg.snapshot().cooldown_ms, 18);

    let intensity_change = cfg.update(DspParams {
        intensity: 90,
        ..dsp_only
    });
    assert!(intensity_change.hardware_config_changed);
    assert_eq!(cfg.snapshot().intensity, 90);

    let enable_change = cfg.update(DspParams {
        enabled: false,
        intensity: 90,
        ..dsp_only
    });
    assert!(enable_change.hardware_config_changed);
    assert!(!cfg.snapshot().enabled);
}

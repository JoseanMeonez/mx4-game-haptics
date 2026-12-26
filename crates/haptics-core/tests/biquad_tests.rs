use core::f32::consts::TAU;

use haptics_core::dsp::biquad::BiquadLowPass;

fn sine_rms_after_settle(filter: &mut BiquadLowPass, freq_hz: f32, sample_rate: f32) -> f32 {
    let total = 4800usize;
    let settle = 2400usize;
    let mut sum_sq = 0.0f32;
    for i in 0..total {
        let sample = (TAU * freq_hz * i as f32 / sample_rate).sin();
        let out = filter.process_sample(sample);
        if i >= settle {
            sum_sq += out * out;
        }
    }
    (sum_sq / (total - settle) as f32).sqrt()
}

#[test]
fn passes_low_frequency_and_attenuates_high_frequency() {
    let sample_rate = 48_000.0;
    let mut low_filter = BiquadLowPass::new(sample_rate, 120.0);
    let rms_80 = sine_rms_after_settle(&mut low_filter, 80.0, sample_rate);

    let mut high_filter = BiquadLowPass::new(sample_rate, 120.0);
    let rms_2k = sine_rms_after_settle(&mut high_filter, 2_000.0, sample_rate);

    assert!(
        rms_80 > 0.5,
        "expected 80 Hz pass-through RMS > 0.5, got {rms_80}"
    );
    assert!(rms_2k < 0.05, "expected 2 kHz RMS < 0.05, got {rms_2k}");
}

#[test]
fn live_cutoff_update_and_reset_keep_state_clean() {
    let mut filter = BiquadLowPass::new(48_000.0, 120.0);
    assert!(filter.process_sample(1.0).is_finite());
    filter.set_cutoff(60.0);
    assert!(filter.process_sample(0.5).is_finite());
    filter.set_cutoff(160.0);
    filter.reset();
    assert_eq!(filter.process_sample(0.0), 0.0);
}

#[test]
fn non_finite_cutoffs_produce_finite_output() {
    let mut filter = BiquadLowPass::new(48_000.0, f32::NAN);
    assert!(filter.process_sample(0.5).is_finite());

    filter.set_cutoff(f32::NAN);
    assert!(filter.process_sample(0.5).is_finite());

    let mut live_filter = BiquadLowPass::new(48_000.0, 60.0);
    live_filter.set_cutoff(f32::NAN);
    assert!(live_filter.process_sample(0.5).is_finite());

    let mut inf_filter = BiquadLowPass::new(48_000.0, f32::INFINITY);
    assert!(inf_filter.process_sample(0.5).is_finite());
}

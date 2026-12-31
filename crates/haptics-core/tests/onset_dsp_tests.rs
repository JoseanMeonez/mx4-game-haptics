use core::f32::consts::TAU;

use haptics_core::config::DspParams;
use haptics_core::dsp::DspProcessor;
use haptics_core::ports::{HapticEvent, ImpactLevel};

const SAMPLE_RATE: f32 = 48_000.0;
const BLOCK_SIZE: usize = 256;

fn make_sine_block(start_sample: usize, amp: f32, active_end_sample: usize) -> [f32; BLOCK_SIZE] {
    let mut block = [0.0f32; BLOCK_SIZE];
    for (i, slot) in block.iter_mut().enumerate() {
        let idx = start_sample + i;
        if idx < active_end_sample {
            *slot = amp * (TAU * 80.0 * idx as f32 / SAMPLE_RATE).sin();
        }
    }
    block
}

fn collect_events(
    proc: &mut DspProcessor,
    params: &DspParams,
    total_blocks: usize,
    mut sample_fn: impl FnMut(usize) -> f32,
) -> Vec<(u64, HapticEvent)> {
    let mut events = Vec::new();
    let mut block = [0.0f32; BLOCK_SIZE];
    for b in 0..total_blocks {
        let base = b * BLOCK_SIZE;
        for (i, slot) in block.iter_mut().enumerate() {
            *slot = sample_fn(base + i);
        }
        let now_ms = (base as u64 * 1000) / SAMPLE_RATE as u64;
        if let Some(ev) = proc.process_block(&block, params, now_ms) {
            events.push((now_ms, ev));
        }
    }
    events
}

#[test]
fn silence_emits_no_events() {
    let mut proc = DspProcessor::new(SAMPLE_RATE);
    let params = DspParams::default();
    let events = collect_events(&mut proc, &params, 40, |_| 0.0);
    assert!(events.is_empty());
}

#[test]
fn moderate_burst_triggers_light_and_strong_burst_triggers_heavy() {
    let mut params = DspParams::default();
    params.character.enabled = false;

    let mut light_proc = DspProcessor::new(SAMPLE_RATE);
    let light_events = collect_events(&mut light_proc, &params, 8, |idx| {
        if idx < 720 {
            0.15 * (TAU * 80.0 * idx as f32 / SAMPLE_RATE).sin()
        } else {
            0.0
        }
    });
    assert_eq!(light_events.len(), 1);
    assert_eq!(light_events[0].1.level, ImpactLevel::Light);
    assert_eq!(light_events[0].1.waveform_id, params.light_waveform_id);

    let mut heavy_proc = DspProcessor::new(SAMPLE_RATE);
    let heavy_events = collect_events(&mut heavy_proc, &params, 8, |idx| {
        if idx < 720 {
            0.50 * (TAU * 80.0 * idx as f32 / SAMPLE_RATE).sin()
        } else {
            0.0
        }
    });
    assert_eq!(heavy_events.len(), 1);
    assert_eq!(heavy_events[0].1.level, ImpactLevel::Heavy);
    assert_eq!(heavy_events[0].1.waveform_id, params.heavy_waveform_id);
}

#[test]
fn steady_bass_tone_does_not_retrigger_after_warmup() {
    let mut proc = DspProcessor::new(SAMPLE_RATE);
    let params = DspParams::default();
    let events = collect_events(&mut proc, &params, 132, |idx| {
        0.60 * (TAU * 80.0 * idx as f32 / SAMPLE_RATE).sin()
    });
    let after_warmup = events.into_iter().filter(|(t, _)| *t >= 200).count();
    assert_eq!(after_warmup, 0);
}

#[test]
fn cooldown_suppresses_rapid_burst_and_allows_later_burst() {
    let mut proc = DspProcessor::new(SAMPLE_RATE);
    let params = DspParams {
        cooldown_ms: 30,
        ..DspParams::default()
    };
    let in_burst = |idx: usize, start_ms: usize, end_ms: usize| -> bool {
        let ms = idx * 1000 / SAMPLE_RATE as usize;
        ms >= start_ms && ms < end_ms
    };
    let events = collect_events(&mut proc, &params, 25, |idx| {
        if in_burst(idx, 50, 58) || in_burst(idx, 62, 68) || in_burst(idx, 90, 98) {
            0.85 * (TAU * 80.0 * idx as f32 / SAMPLE_RATE).sin()
        } else {
            0.0
        }
    });
    assert_eq!(
        events.len(),
        2,
        "expected first and third bursts only, got {events:?}"
    );
    assert!(events[1].0 >= events[0].0 + 30);
}

#[test]
fn disabled_params_suppress_output() {
    let mut proc = DspProcessor::new(SAMPLE_RATE);
    let params = DspParams {
        enabled: false,
        ..DspParams::default()
    };
    let block = make_sine_block(0, 1.0, BLOCK_SIZE);
    assert!(proc.process_block(&block, &params, 10).is_none());
}

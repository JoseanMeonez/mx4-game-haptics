use core::f32::consts::TAU;

use haptics_core::config::{CharacterParams, DspParams};
use haptics_core::dsp::DspProcessor;
use haptics_core::ports::{HapticEvent, ImpactLevel};

const SAMPLE_RATE: f32 = 48_000.0;
const BLOCK_SIZE: usize = 128;

fn character_params() -> DspParams {
    DspParams {
        character: CharacterParams {
            enabled: true,
            ..CharacterParams::default()
        },
        ..DspParams::default()
    }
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

fn burst(amp: f32, duration_ms: u64, hz: f32) -> impl Fn(usize) -> f32 {
    move |idx| {
        if idx < duration_ms as usize * 48 {
            amp * (TAU * hz * idx as f32 / SAMPLE_RATE).sin()
        } else {
            0.0
        }
    }
}

#[test]
fn sharp_sudden_burst_triggers_sharp_waveform_without_lookahead() {
    let params = character_params();
    let mut proc = DspProcessor::new(SAMPLE_RATE);
    let events = collect_events(&mut proc, &params, 12, burst(0.5, 50, 80.0));
    assert!(!events.is_empty());
    assert_eq!(events[0].1.level, ImpactLevel::Sharp);
    assert_eq!(events[0].1.waveform_id, params.character.sharp_waveform_id);
    assert!(events[0].0 <= 3);
}

#[test]
fn gradual_swell_triggers_sustained_waveform() {
    let params = character_params();
    let mut proc = DspProcessor::new(SAMPLE_RATE);
    let swell = |idx: usize| {
        let t = idx as f32 / SAMPLE_RATE;
        let amp = if t < 0.25 {
            0.35 * (t / 0.25)
        } else if t < 0.9 {
            0.35
        } else {
            0.0
        };
        amp * (TAU * 60.0 * t).sin()
    };
    let events = collect_events(&mut proc, &params, 80, swell);
    assert!(!events.is_empty());
    assert_eq!(events[0].1.level, ImpactLevel::Sustained);
    assert_eq!(
        events[0].1.waveform_id,
        params.character.sustained_waveform_id
    );
}

#[test]
fn quiet_burst_triggers_light_waveform() {
    let params = character_params();
    let mut proc = DspProcessor::new(SAMPLE_RATE);
    let events = collect_events(&mut proc, &params, 12, burst(0.15, 40, 80.0));
    assert!(!events.is_empty());
    assert_eq!(events[0].1.level, ImpactLevel::Light);
    assert_eq!(events[0].1.waveform_id, params.light_waveform_id);
}

#[test]
fn mid_attack_thud_triggers_damp_waveform() {
    let params = character_params();
    let mut proc = DspProcessor::new(SAMPLE_RATE);
    let thud = |idx: usize| {
        let t = idx as f32 / SAMPLE_RATE;
        if t < 0.05 {
            1.5 * (t / 0.05) * (TAU * 80.0 * t).sin()
        } else {
            1.5 * (-(t - 0.05) / 0.08).exp() * (TAU * 80.0 * t).sin()
        }
    };
    let events = collect_events(&mut proc, &params, 20, thud);
    assert!(!events.is_empty());
    assert_eq!(events[0].1.level, ImpactLevel::Damp);
    assert_eq!(events[0].1.waveform_id, params.character.damp_waveform_id);
}

#[test]
fn sustained_tone_emits_sharp_head_then_tail_then_sustained() {
    let params = character_params();
    let mut proc = DspProcessor::new(SAMPLE_RATE);
    let events = collect_events(&mut proc, &params, 40, burst(0.5, 300, 80.0));
    assert!(events.len() >= 3);
    assert_eq!(events[0].1.level, ImpactLevel::Sharp);
    assert_eq!(events[1].1.level, ImpactLevel::Tail);
    assert_eq!(
        events[1].1.waveform_id,
        params.character.sustained_waveform_id
    );
    assert_eq!(events[2].1.level, ImpactLevel::Sustained);
}

#[test]
fn sustained_lockout_suppresses_repeated_sustained_events() {
    let params = character_params();
    let mut proc = DspProcessor::new(SAMPLE_RATE);
    let events = collect_events(&mut proc, &params, 113, burst(0.5, 300, 80.0));
    let sustained = events
        .iter()
        .filter(|(_, ev)| ev.level == ImpactLevel::Sustained)
        .count();
    assert_eq!(sustained, 1, "got {events:?}");

    let mut unlocked = character_params();
    unlocked.character.sustain_lockout_ms = 0;
    let mut unlocked_proc = DspProcessor::new(SAMPLE_RATE);
    let unlocked_events = collect_events(&mut unlocked_proc, &unlocked, 113, burst(0.5, 300, 80.0));
    let unlocked_sustained = unlocked_events
        .iter()
        .filter(|(_, ev)| ev.level == ImpactLevel::Sustained)
        .count();
    assert!(unlocked_sustained > 1, "got {unlocked_events:?}");
}

#[test]
fn short_burst_does_not_fire_tail() {
    let params = character_params();
    let mut proc = DspProcessor::new(SAMPLE_RATE);
    let events = collect_events(&mut proc, &params, 30, burst(0.8, 25, 80.0));
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].1.level, ImpactLevel::Sharp);
}

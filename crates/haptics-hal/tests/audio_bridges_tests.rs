use haptics_core::engine::audio_ring;
use haptics_core::ports::AudioTarget;
use haptics_hal::audio::coreaudio_bridge::{
    aggregate_device_uid, ingest_coreaudio_interleaved_f32, ingest_coreaudio_planar_f32,
    CoreAudioTapPlan, TccSilenceTracker,
};
use haptics_hal::audio::pipewire_bridge::{
    ingest_pipewire_f32_chunk, should_restart_stream, PipeWireStreamSpec,
};
use haptics_hal::audio::platform::{linux_udev_permission_hint, macos_tcc_permission_hint};

#[test]
fn pipewire_spec_and_chunk_ingestion_handle_offsets_and_bounds() {
    let sys_spec = PipeWireStreamSpec::from_target(&AudioTarget::SystemOutput);
    assert!(sys_spec.capture_sink);
    assert_eq!(sys_spec.target_object, None);
    let proc_spec = PipeWireStreamSpec::from_target(&AudioTarget::Process {
        executable: "cs2".to_owned(),
    });
    assert_eq!(proc_spec.target_object.as_deref(), Some("cs2"));

    let mut raw = vec![0u8; 4]; // 4-byte offset prefix
    for sample in [0.25f32, 0.75, 0.5, 0.5, f32::NAN, 1.0] {
        raw.extend_from_slice(&sample.to_le_bytes());
    }
    let (mut prod, mut cons) = audio_ring(16);
    let mut scratch = [0.0f32; 8];
    let pushed = ingest_pipewire_f32_chunk(&raw, 4, 24, 2, &mut scratch, &mut prod);
    assert_eq!(pushed, 3);
    let mut out = [0.0f32; 3];
    assert_eq!(cons.pop_block(&mut out), 3);
    assert_eq!(out, [0.5, 0.5, 0.5]);
    assert_eq!(
        ingest_pipewire_f32_chunk(&raw, 999, 16, 2, &mut scratch, &mut prod),
        0
    );
}

#[test]
fn coreaudio_interleaved_and_planar_ingestion_mix_mono_and_detect_silence() {
    assert_eq!(
        CoreAudioTapPlan::from_target(&AudioTarget::SystemOutput),
        CoreAudioTapPlan::GlobalStereoMixdown
    );
    let (mut prod, mut cons) = audio_ring(16);
    let (n, silent) =
        ingest_coreaudio_interleaved_f32(&[0.2, 0.6, f32::INFINITY, 0.8], 2, &mut prod);
    assert_eq!((n, silent), (2, false));
    let (p, p_silent) = ingest_coreaudio_planar_f32(&[&[0.0, 0.0], &[0.0, 0.0]], &mut prod);
    assert_eq!((p, p_silent), (2, true));

    let mut out = [0.0f32; 4];
    assert_eq!(cons.pop_block(&mut out), 4);
    assert_eq!(out, [0.4, 0.4, 0.0, 0.0]);
}

#[test]
fn tcc_silence_tracker_triggers_hint_and_resets_on_audio() {
    let mut tracker = TccSilenceTracker::new(3);
    assert!(!tracker.record_callback(true));
    assert!(!tracker.record_callback(true));
    assert!(tracker.record_callback(true));
    assert!(tracker.silence_suspected());
    assert!(!tracker.record_callback(false));
    assert!(!tracker.silence_suspected());
}

#[test]
fn permission_hints_include_udev_and_tcc_guidance() {
    let udev = linux_udev_permission_hint("Permission denied");
    assert!(udev.contains("SUBSYSTEM==\"hidraw\""));
    assert!(udev.contains("046d"));
    assert!(udev.contains("uaccess"));

    let tcc = macos_tcc_permission_hint("status -50");
    assert!(tcc.contains("kTCCServiceAudioCapture"));
    assert!(tcc.contains("System Settings"));
    assert!(tcc.contains("code-sign"));
}

#[test]
fn pipewire_target_sanitization_and_reconnect_state_helper() {
    let valid = PipeWireStreamSpec::from_target(&AudioTarget::Process {
        executable: "  cs2  ".to_owned(),
    });
    assert_eq!(valid.sanitized_target_object(), Some("cs2"));
    let empty = PipeWireStreamSpec::from_target(&AudioTarget::Process {
        executable: "   ".to_owned(),
    });
    assert_eq!(empty.sanitized_target_object(), None);
    let nul = PipeWireStreamSpec::from_target(&AudioTarget::Process {
        executable: "cs2\0evil".to_owned(),
    });
    assert_eq!(nul.sanitized_target_object(), None);

    assert!(should_restart_stream(false, true, false));
    assert!(should_restart_stream(true, false, true));
    assert!(!should_restart_stream(false, false, true));
    assert!(!should_restart_stream(false, false, false));
}

#[test]
fn coreaudio_aggregate_uid_differs_from_subtap_uid() {
    let uid = aggregate_device_uid("ABC-123");
    assert!(uid.contains("ABC-123"));
    assert_ne!(uid, "ABC-123");
    let (mut prod, _cons) = audio_ring(16);
    assert_eq!(
        ingest_coreaudio_planar_f32(&[&[], &[]], &mut prod),
        (0, true)
    );
}

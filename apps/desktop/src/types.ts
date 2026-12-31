export type ProfileModeDto = "auto" | "manual";

export type AudioTargetDto =
  | { kind: "system" }
  | { kind: "process"; executable: string };

export interface LiveParamsDto {
  enabled: boolean;
  lowpass_hz: number;
  threshold: number;
  heavy_threshold_multiplier: number;
  cooldown_ms: number;
  intensity: number;
  light_waveform_id: number;
  heavy_waveform_id: number;
  character_enabled: boolean;
  sharp_waveform_id: number;
  damp_waveform_id: number;
  sustained_waveform_id: number;
  sharp_max_ratio: number;
  sustain_min_ratio: number;
  tail_sustain_ratio: number;
  tail_hold_ms: number;
  sustain_lockout_ms: number;
}

export interface ProfileDto {
  name: string;
  match_executables: string[];
  dsp: LiveParamsDto;
}

export interface ProfilesSnapshotDto {
  active_mode: ProfileModeDto;
  selected_profile: string;
  profiles: ProfileDto[];
}

export interface AudioTargetsDto {
  process_selection_supported: boolean;
  active_target: AudioTargetDto;
  processes: string[];
}

export interface StatusSnapshot {
  connected: boolean;
  transport: string | null;
  waveforms: number[];
  audio_target: AudioTargetDto;
  active_profile: string;
  active_mode: ProfileModeDto;
  foreground_app: string | null;
  permission_warning: string | null;
  live_params: LiveParamsDto;
}

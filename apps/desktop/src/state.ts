import type { LiveParamsDto, ProfilesSnapshotDto } from "./types";

export type DspSliderKey =
  | "lowpass_hz"
  | "threshold"
  | "heavy_threshold_multiplier"
  | "cooldown_ms"
  | "intensity";

export interface DspSliderSpec {
  key: DspSliderKey;
  label: string;
  min: number;
  max: number;
  step: number;
  format: (v: number) => string;
}

export const DSP_SLIDER_SPECS: readonly DspSliderSpec[] = [
  {
    key: "lowpass_hz",
    label: "Low-Pass Cutoff",
    min: 30,
    max: 160,
    step: 1,
    format: (v) => `${Math.round(v)} Hz`,
  },
  {
    key: "threshold",
    label: "Onset Threshold",
    min: 0.001,
    max: 1.0,
    step: 0.005,
    format: (v) => v.toFixed(3),
  },
  {
    key: "heavy_threshold_multiplier",
    label: "Heavy Ratio",
    min: 1.0,
    max: 10.0,
    step: 0.05,
    format: (v) => `${v.toFixed(2)}×`,
  },
  {
    key: "cooldown_ms",
    label: "Cooldown Gate",
    min: 16,
    max: 500,
    step: 1,
    format: (v) => `${Math.round(v)} ms`,
  },
  {
    key: "intensity",
    label: "Hardware Intensity",
    min: 0,
    max: 100,
    step: 1,
    format: (v) => `${Math.round(v)}%`,
  },
];

const FALLBACK_WAVEFORM_IDS = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14];

export interface WaveformOption {
  id: number;
  supported: boolean;
}

export function buildWaveformOptions(discovered: number[], boundId: number): WaveformOption[] {
  const base = discovered.length > 0 ? discovered : FALLBACK_WAVEFORM_IDS;
  const options: WaveformOption[] = base.map((id) => ({ id, supported: true }));
  const safeBound = Math.max(0, Math.min(255, Math.round(boundId)));
  if (!options.some((option) => option.id === safeBound)) {
    options.push({ id: safeBound, supported: false });
  }
  return options;
}

export interface ProfileDraft {
  name: string;
  executables: string;
  dirty: boolean;
}

function clamp(value: number, min: number, max: number, fallback: number): number {
  if (!Number.isFinite(value)) {
    return fallback;
  }
  return Math.min(max, Math.max(min, value));
}

export function clampLiveParams(params: LiveParamsDto): LiveParamsDto {
  return {
    enabled: params.enabled,
    lowpass_hz: clamp(params.lowpass_hz, 30, 160, 100),
    threshold: clamp(params.threshold, 0.001, 1, 0.05),
    heavy_threshold_multiplier: clamp(params.heavy_threshold_multiplier, 1, 10, 1.75),
    cooldown_ms: Math.round(clamp(params.cooldown_ms, 16, 500, 40)),
    intensity: Math.round(clamp(params.intensity, 0, 100, 80)),
    light_waveform_id: Math.max(0, Math.min(255, Math.round(params.light_waveform_id))),
    heavy_waveform_id: Math.max(0, Math.min(255, Math.round(params.heavy_waveform_id))),
  };
}

export function formatWaveformHex(id: number): string {
  return `0x${Math.max(0, Math.min(255, Math.round(id))).toString(16).padStart(2, "0")}`;
}

export function sliderFillPercent(value: number, min: number, max: number): number {
  if (!Number.isFinite(value) || !Number.isFinite(min) || !Number.isFinite(max) || max <= min) {
    return 0;
  }
  const ratio = (value - min) / (max - min);
  return Math.round(Math.min(100, Math.max(0, ratio * 100)) * 10) / 10;
}

export function waveformRoleBadge(id: number, params: LiveParamsDto): "L" | "H" | "L·H" | null {
  const isLight = params.light_waveform_id === id;
  const isHeavy = params.heavy_waveform_id === id;
  if (isLight && isHeavy) {
    return "L·H";
  }
  if (isLight) {
    return "L";
  }
  if (isHeavy) {
    return "H";
  }
  return null;
}

export function formatConnectionLabel(connected: boolean, transport: string | null): string {
  if (!connected) {
    return "Disconnected";
  }
  if (transport === "Logi Bolt") {
    return "Connected — Logi Bolt";
  }
  if (transport === "Bluetooth LE") {
    return "Connected — BLE";
  }
  return transport ? `Connected — ${transport}` : "Connected";
}

export function parseExecutableList(raw: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const part of raw.split(/[,\n]/)) {
    const cleaned = part.trim().toLowerCase();
    if (!cleaned || seen.has(cleaned)) {
      continue;
    }
    seen.add(cleaned);
    out.push(cleaned);
  }
  return out;
}

export function formatExecutableList(list: string[]): string {
  return list.join(", ");
}

export function validateProfileDraft(name: string, _executables: string[]): string | null {
  if (name.trim().length === 0) {
    return "Profile name is required.";
  }
  return null;
}

export function syncDraftFromSnapshots(
  draft: ProfileDraft,
  profiles: ProfilesSnapshotDto,
  activeProfileName: string,
): ProfileDraft {
  if (draft.dirty) {
    return draft;
  }
  const targetName =
    profiles.active_mode === "auto" ? activeProfileName : profiles.selected_profile;
  const profile =
    profiles.profiles.find((entry) => entry.name === targetName) ?? profiles.profiles[0];
  if (!profile) {
    return { name: "default", executables: "", dirty: false };
  }
  return {
    name: profile.name,
    executables: formatExecutableList(profile.match_executables),
    dirty: false,
  };
}

export function shouldAcceptParamsReply(replySeq: number, latestSentSeq: number): boolean {
  return replySeq >= latestSentSeq;
}

export interface Debouncer<T> {
  call: (value: T) => void;
  flush: () => void;
  cancel: () => void;
}

export function createDebouncer<T>(fn: (value: T) => void, waitMs: number): Debouncer<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pending: T | undefined;
  let hasPending = false;

  const clearTimer = () => {
    if (timer !== undefined) {
      clearTimeout(timer);
      timer = undefined;
    }
  };

  return {
    call: (value: T) => {
      pending = value;
      hasPending = true;
      clearTimer();
      timer = setTimeout(() => {
        timer = undefined;
        if (hasPending) {
          hasPending = false;
          fn(pending as T);
        }
      }, waitMs);
    },
    flush: () => {
      clearTimer();
      if (hasPending) {
        hasPending = false;
        fn(pending as T);
      }
    },
    cancel: () => {
      clearTimer();
      hasPending = false;
    },
  };
}

export function debounce<T>(fn: (value: T) => void, waitMs: number): (value: T) => void {
  const debouncer = createDebouncer(fn, waitMs);
  return (value: T) => debouncer.call(value);
}

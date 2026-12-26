import type { LiveParamsDto } from "./types";

function clamp(value: number, min: number, max: number, fallback: number): number {
  if (!Number.isFinite(value)) {
    return fallback;
  }
  return Math.min(max, Math.max(min, value));
}

export function clampLiveParams(params: LiveParamsDto): LiveParamsDto {
  return {
    enabled: params.enabled,
    lowpass_hz: clamp(params.lowpass_hz, 30, 160, 120),
    threshold: clamp(params.threshold, 0.001, 1, 0.22),
    heavy_threshold_multiplier: clamp(params.heavy_threshold_multiplier, 1, 10, 1.8),
    cooldown_ms: Math.round(clamp(params.cooldown_ms, 16, 500, 24)),
    intensity: Math.round(clamp(params.intensity, 0, 100, 75)),
    light_waveform_id: Math.max(0, Math.min(255, Math.round(params.light_waveform_id))),
    heavy_waveform_id: Math.max(0, Math.min(255, Math.round(params.heavy_waveform_id))),
  };
}

export function formatWaveformHex(id: number): string {
  return `0x${Math.max(0, Math.min(255, Math.round(id))).toString(16).padStart(2, "0")}`;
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

export function debounce<T>(fn: (value: T) => void, waitMs: number): (value: T) => void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  return (value: T) => {
    if (timer !== undefined) {
      clearTimeout(timer);
    }
    timer = setTimeout(() => {
      timer = undefined;
      fn(value);
    }, waitMs);
  };
}

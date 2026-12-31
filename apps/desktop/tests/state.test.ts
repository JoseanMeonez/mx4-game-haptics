import { describe, expect, it, vi } from "vitest";
import {
  buildWaveformOptions,
  clampLiveParams,
  createDebouncer,
  debounce,
  DSP_SLIDER_SPECS,
  formatConnectionLabel,
  formatExecutableList,
  formatWaveformHex,
  parseExecutableList,
  shouldAcceptParamsReply,
  sliderFillPercent,
  syncDraftFromSnapshots,
  validateProfileDraft,
  waveformRoleBadge,
} from "../src/state";
import type { ProfileDraft } from "../src/state";
import type { LiveParamsDto, ProfilesSnapshotDto } from "../src/types";

const BASE_DSP: LiveParamsDto = {
  enabled: true,
  lowpass_hz: 120,
  threshold: 0.22,
  heavy_threshold_multiplier: 1.8,
  cooldown_ms: 24,
  intensity: 75,
  light_waveform_id: 4,
  heavy_waveform_id: 1,
  character_enabled: true,
  sharp_waveform_id: 2,
  damp_waveform_id: 3,
  sustained_waveform_id: 9,
  sharp_max_ratio: 0.3,
  sustain_min_ratio: 0.45,
  tail_sustain_ratio: 0.6,
  tail_hold_ms: 35,
  sustain_lockout_ms: 300,
};

describe("desktop pure state helpers", () => {
  it("clamps live DSP parameters to core safety bounds", () => {
    const clamped = clampLiveParams({
      ...BASE_DSP,
      enabled: true,
      lowpass_hz: 400,
      threshold: 0,
      heavy_threshold_multiplier: 99,
      cooldown_ms: 4,
      intensity: 150,
      sharp_max_ratio: 9,
      sustain_lockout_ms: 9999,
    });
    expect(clamped.lowpass_hz).toBe(160);
    expect(clamped.threshold).toBe(0.001);
    expect(clamped.heavy_threshold_multiplier).toBe(10);
    expect(clamped.cooldown_ms).toBe(16);
    expect(clamped.intensity).toBe(100);
    expect(clamped.sharp_max_ratio).toBe(1);
    expect(clamped.sustain_lockout_ms).toBe(2000);
  });

  it("formats waveform IDs and connection labels cleanly", () => {
    expect(formatWaveformHex(1)).toBe("0x01");
    expect(formatWaveformHex(14)).toBe("0x0e");
    expect(formatConnectionLabel(false, null)).toBe("Disconnected");
    expect(formatConnectionLabel(true, "Logi Bolt")).toBe("Connected — Logi Bolt");
    expect(formatConnectionLabel(true, "Bluetooth LE")).toBe("Connected — BLE");
  });

  it("parses and formats executable lists without empties or duplicates", () => {
    const parsed = parseExecutableList(" CS2.EXE, cs2, , cs2.exe\nDOOM.exe ");
    expect(parsed).toEqual(["cs2.exe", "cs2", "doom.exe"]);
    expect(formatExecutableList(parsed)).toBe("cs2.exe, cs2, doom.exe");
  });

  it("validates profile drafts and protects default", () => {
    expect(validateProfileDraft("   ", [])).toBe("Profile name is required.");
    expect(validateProfileDraft("cs2", ["cs2.exe"])).toBeNull();
    expect(validateProfileDraft("default", [])).toBeNull();
  });

  it("coalesces rapid updates via debounce", () => {
    vi.useFakeTimers();
    const spy = vi.fn();
    const send = debounce(spy, 40);
    send(1);
    send(2);
    send(3);
    expect(spy).not.toHaveBeenCalled();
    vi.advanceTimersByTime(40);
    expect(spy).toHaveBeenCalledTimes(1);
    expect(spy).toHaveBeenCalledWith(3);
    vi.useRealTimers();
  });

  it("preserves_dirty_draft_across_status_updates_and_picks_active_profile_in_auto", () => {
    const profiles: ProfilesSnapshotDto = {
      active_mode: "auto",
      selected_profile: "default",
      profiles: [
        { name: "default", match_executables: [], dsp: { ...BASE_DSP } },
        { name: "cs2", match_executables: ["cs2.exe"], dsp: { ...BASE_DSP, intensity: 90 } },
      ],
    };
    const dirty: ProfileDraft = { name: "unsaved", executables: "raw.exe", dirty: true };
    expect(syncDraftFromSnapshots(dirty, profiles, "cs2")).toBe(dirty);

    const switched: ProfilesSnapshotDto = {
      ...profiles,
      active_mode: "manual",
      selected_profile: "default",
    };
    expect(syncDraftFromSnapshots(dirty, switched, "default")).toBe(dirty);

    const clean: ProfileDraft = { name: "default", executables: "", dirty: false };
    expect(syncDraftFromSnapshots(clean, profiles, "cs2")).toEqual({
      name: "cs2",
      executables: "cs2.exe",
      dirty: false,
    });
    expect(syncDraftFromSnapshots(clean, switched, "cs2")).toEqual({
      name: "default",
      executables: "",
      dirty: false,
    });
  });

  it("rejects_stale_live_params_replies_and_flushes_debouncer", () => {
    vi.useFakeTimers();
    const spy = vi.fn();
    const debouncer = createDebouncer(spy, 40);
    debouncer.call(1);
    debouncer.call(2);
    debouncer.flush();
    expect(spy).toHaveBeenCalledTimes(1);
    expect(spy).toHaveBeenCalledWith(2);
    debouncer.flush();
    expect(spy).toHaveBeenCalledTimes(1);
    debouncer.call(3);
    debouncer.cancel();
    vi.advanceTimersByTime(40);
    expect(spy).toHaveBeenCalledTimes(1);
    expect(shouldAcceptParamsReply(1, 2)).toBe(false);
    expect(shouldAcceptParamsReply(2, 2)).toBe(true);
    expect(shouldAcceptParamsReply(2, 3)).toBe(false);
    vi.useRealTimers();
  });

  it("slider_specs_match_core_bounds_and_waveform_options_keep_unsupported_binding", () => {
    const byKey = new Map(DSP_SLIDER_SPECS.map((spec) => [spec.key, spec]));
    expect(byKey.get("lowpass_hz")).toMatchObject({ min: 30, max: 160 });
    expect(byKey.get("threshold")).toMatchObject({ min: 0.001, max: 1.0, step: 0.005 });
    expect(byKey.get("heavy_threshold_multiplier")).toMatchObject({ min: 1.0, max: 10.0 });
    expect(byKey.get("cooldown_ms")).toMatchObject({ min: 16, max: 500 });
    expect(byKey.get("intensity")).toMatchObject({ min: 0, max: 100 });

    const options = buildWaveformOptions([0, 1, 4], 9);
    expect(options.map((option) => option.id)).toEqual([0, 1, 4, 9]);
    expect(options.find((option) => option.id === 9)?.supported).toBe(false);
    expect(options.find((option) => option.id === 1)?.supported).toBe(true);
  });

  it("computes slider fill percentages and waveform role badges cleanly", () => {
    expect(sliderFillPercent(30, 30, 160)).toBe(0);
    expect(sliderFillPercent(160, 30, 160)).toBe(100);
    expect(sliderFillPercent(95, 30, 160)).toBe(50);
    expect(sliderFillPercent(Number.NaN, 0, 100)).toBe(0);
    expect(sliderFillPercent(50, 100, 100)).toBe(0);

    expect(waveformRoleBadge(4, BASE_DSP)).toBe("L");
    expect(waveformRoleBadge(1, BASE_DSP)).toBe("H");
    expect(waveformRoleBadge(2, BASE_DSP)).toBe("Sh");
    expect(waveformRoleBadge(3, BASE_DSP)).toBe("D");
    expect(waveformRoleBadge(9, BASE_DSP)).toBe("Su");
    expect(waveformRoleBadge(14, BASE_DSP)).toBeNull();
    expect(waveformRoleBadge(4, { ...BASE_DSP, heavy_waveform_id: 4 })).toBe("L·H");
  });
});

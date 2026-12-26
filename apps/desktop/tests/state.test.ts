import { describe, expect, it, vi } from "vitest";
import {
  clampLiveParams,
  debounce,
  formatConnectionLabel,
  formatExecutableList,
  formatWaveformHex,
  parseExecutableList,
  validateProfileDraft,
} from "../src/state";

describe("desktop pure state helpers", () => {
  it("clamps live DSP parameters to core safety bounds", () => {
    const clamped = clampLiveParams({
      enabled: true,
      lowpass_hz: 400,
      threshold: 0,
      heavy_threshold_multiplier: 99,
      cooldown_ms: 4,
      intensity: 150,
      light_waveform_id: 4,
      heavy_waveform_id: 1,
    });
    expect(clamped.lowpass_hz).toBe(160);
    expect(clamped.threshold).toBe(0.001);
    expect(clamped.heavy_threshold_multiplier).toBe(10);
    expect(clamped.cooldown_ms).toBe(16);
    expect(clamped.intensity).toBe(100);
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
});

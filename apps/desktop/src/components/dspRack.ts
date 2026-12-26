import type { AudioTargetDto, AudioTargetsDto, LiveParamsDto } from "../types";

export interface DspRackCallbacks {
  onParamsChange: (next: LiveParamsDto) => void;
  onAudioTargetChange: (target: AudioTargetDto) => void;
  onRefreshProcesses: () => void;
}

interface SliderSpec {
  key: keyof Pick<
    LiveParamsDto,
    "lowpass_hz" | "threshold" | "heavy_threshold_multiplier" | "cooldown_ms" | "intensity"
  >;
  label: string;
  min: number;
  max: number;
  step: number;
  format: (v: number) => string;
}

const SLIDERS: SliderSpec[] = [
  { key: "lowpass_hz", label: "Low-Pass Cutoff", min: 30, max: 160, step: 1, format: (v) => `${Math.round(v)} Hz` },
  { key: "threshold", label: "Onset Threshold", min: 0.05, max: 0.8, step: 0.01, format: (v) => v.toFixed(2) },
  { key: "heavy_threshold_multiplier", label: "Heavy Ratio", min: 1.0, max: 4.0, step: 0.05, format: (v) => `${v.toFixed(2)}×` },
  { key: "cooldown_ms", label: "Cooldown Gate", min: 16, max: 200, step: 1, format: (v) => `${Math.round(v)} ms` },
  { key: "intensity", label: "Hardware Intensity", min: 0, max: 100, step: 1, format: (v) => `${Math.round(v)}%` },
];

export function renderDspRack(
  container: HTMLElement,
  params: LiveParamsDto,
  audioTargets: AudioTargetsDto,
  callbacks: DspRackCallbacks,
): void {
  container.className = "module";
  const title = document.createElement("h2");
  title.className = "module-title";
  title.textContent = "Audio Source & Live DSP";
  container.replaceChildren(title);
  container.appendChild(buildSourceSelect(audioTargets, callbacks));

  const current = { ...params };
  for (const spec of SLIDERS) {
    container.appendChild(buildSlider(spec, current, callbacks.onParamsChange));
  }
}

function buildSourceSelect(
  audioTargets: AudioTargetsDto,
  callbacks: DspRackCallbacks,
): HTMLDivElement {
  const sourceWrap = document.createElement("div");
  sourceWrap.className = "control-row";
  const select = document.createElement("select");
  select.add(new Option("System Output Loopback", "system"));

  const running = new Set(audioTargets.processes);
  const options = [...audioTargets.processes];
  const active = audioTargets.active_target;
  if (active.kind === "process" && !running.has(active.executable)) {
    options.push(active.executable);
  }
  for (const executable of options) {
    const suffix = running.has(executable) ? "" : " (not running)";
    select.add(new Option(`Process: ${executable}${suffix}`, `proc:${executable}`));
  }
  select.value = active.kind === "process" ? `proc:${active.executable}` : "system";
  select.addEventListener("change", () => {
    const value = select.value;
    callbacks.onAudioTargetChange(
      value.startsWith("proc:")
        ? { kind: "process", executable: value.slice(5) }
        : { kind: "system" },
    );
  });

  const row = document.createElement("div");
  row.className = "inline-row";
  row.appendChild(select);
  const refresh = document.createElement("button");
  refresh.type = "button";
  refresh.className = "btn";
  refresh.textContent = "Refresh";
  refresh.disabled = !audioTargets.process_selection_supported;
  refresh.addEventListener("click", callbacks.onRefreshProcesses);
  row.appendChild(refresh);
  sourceWrap.appendChild(row);
  if (!audioTargets.process_selection_supported) {
    const note = document.createElement("span");
    note.className = "badge";
    note.textContent = "Per-process capture unavailable on this OS — using system output.";
    sourceWrap.appendChild(note);
  }
  return sourceWrap;
}

function buildSlider(
  spec: SliderSpec,
  current: LiveParamsDto,
  onParamsChange: (next: LiveParamsDto) => void,
): HTMLDivElement {
  const control = document.createElement("div");
  control.className = "control-row";
  const head = document.createElement("div");
  head.className = "control-label";
  const label = document.createElement("span");
  label.textContent = spec.label;
  const readout = document.createElement("span");
  readout.className = "control-val";
  readout.textContent = spec.format(current[spec.key]);
  head.append(label, readout);

  const input = document.createElement("input");
  input.type = "range";
  input.min = String(spec.min);
  input.max = String(spec.max);
  input.step = String(spec.step);
  input.value = String(current[spec.key]);
  input.addEventListener("input", () => {
    const nextValue = Number(input.value);
    current[spec.key] = nextValue;
    readout.textContent = spec.format(nextValue);
    onParamsChange({ ...current });
  });
  control.append(head, input);
  return control;
}

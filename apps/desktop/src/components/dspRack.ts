import {
  clampLiveParams,
  DSP_SLIDER_SPECS,
  sliderFillPercent,
  type DspSliderSpec,
} from "../state";
import type { AudioTargetDto, AudioTargetsDto, LiveParamsDto } from "../types";
import { createIcon } from "./icons";

export interface DspRackCallbacks {
  onParamsChange: (next: LiveParamsDto) => void;
  onAudioTargetChange: (target: AudioTargetDto) => void;
  onRefreshProcesses: () => void;
}

export function renderDspRack(
  container: HTMLElement,
  params: LiveParamsDto,
  audioTargets: AudioTargetsDto,
  callbacks: DspRackCallbacks,
): void {
  container.className = "glass-panel";

  const head = document.createElement("div");
  head.className = "panel-head";

  const titleGroup = document.createElement("div");
  titleGroup.className = "panel-title-group";
  titleGroup.appendChild(createIcon("sliders", 16));
  const title = document.createElement("h2");
  title.className = "panel-title";
  title.textContent = "Audio & Response";
  titleGroup.appendChild(title);

  head.append(titleGroup, buildSourcePicker(audioTargets, callbacks));

  const stack = document.createElement("div");
  stack.className = "slider-stack";
  const current = { ...params };
  for (const spec of DSP_SLIDER_SPECS) {
    stack.appendChild(buildSlider(spec, current, callbacks.onParamsChange));
  }

  container.replaceChildren(head);
  if (!audioTargets.process_selection_supported) {
    const note = document.createElement("p");
    note.className = "helper-note";
    note.textContent = "Per-app capture unavailable on this OS — listening to system output.";
    container.appendChild(note);
  }
  container.appendChild(stack);
}

function buildSourcePicker(
  audioTargets: AudioTargetsDto,
  callbacks: DspRackCallbacks,
): HTMLDivElement {
  const picker = document.createElement("div");
  picker.className = "source-picker";

  const selectWrap = document.createElement("div");
  selectWrap.className = "select-wrap compact";

  const select = document.createElement("select");
  select.id = "audio-source-select";
  select.setAttribute("aria-label", "Audio source");
  select.add(new Option("System Output", "system"));

  const running = new Set(audioTargets.processes);
  const options = [...audioTargets.processes];
  const active = audioTargets.active_target;
  if (active.kind === "process" && !running.has(active.executable)) {
    options.push(active.executable);
  }
  for (const executable of options) {
    const suffix = running.has(executable) ? "" : " (offline)";
    select.add(new Option(`${executable}${suffix}`, `proc:${executable}`));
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

  selectWrap.append(select, createIcon("chevron", 14));

  const refresh = document.createElement("button");
  refresh.type = "button";
  refresh.className = "icon-btn";
  refresh.setAttribute("aria-label", "Refresh running applications");
  refresh.title = "Refresh running applications";
  refresh.disabled = !audioTargets.process_selection_supported;
  refresh.appendChild(createIcon("refresh", 14));
  refresh.addEventListener("click", callbacks.onRefreshProcesses);

  picker.append(selectWrap, refresh);
  return picker;
}

function buildSlider(
  spec: DspSliderSpec,
  current: LiveParamsDto,
  onParamsChange: (next: LiveParamsDto) => void,
): HTMLDivElement {
  const row = document.createElement("div");
  row.className = "slider-row";
  const inputId = `dsp-${spec.key}`;

  const top = document.createElement("div");
  top.className = "slider-head";

  const label = document.createElement("label");
  label.className = "slider-label";
  label.htmlFor = inputId;
  label.textContent = spec.label;

  const readout = document.createElement("output");
  readout.className = "slider-value";
  readout.htmlFor = inputId;
  readout.textContent = spec.format(current[spec.key]);

  top.append(label, readout);

  const input = document.createElement("input");
  input.id = inputId;
  input.type = "range";
  input.className = "liquid-range";
  input.min = String(spec.min);
  input.max = String(spec.max);
  input.step = String(spec.step);
  input.value = String(current[spec.key]);
  input.style.setProperty("--fill", `${sliderFillPercent(current[spec.key], spec.min, spec.max)}%`);

  input.addEventListener("input", () => {
    const nextValue = Number(input.value);
    current[spec.key] = nextValue;
    readout.textContent = spec.format(nextValue);
    input.style.setProperty("--fill", `${sliderFillPercent(nextValue, spec.min, spec.max)}%`);
    onParamsChange(clampLiveParams({ ...current }));
  });

  row.append(top, input);
  return row;
}

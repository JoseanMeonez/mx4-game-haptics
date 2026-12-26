import { buildWaveformOptions, formatWaveformHex, waveformRoleBadge } from "../state";
import type { LiveParamsDto } from "../types";
import { createIcon } from "./icons";

export interface WaveformGridCallbacks {
  onTestPulse: (waveformId: number) => void;
  onBindingChange: (next: LiveParamsDto) => void;
}

export function renderWaveformGrid(
  container: HTMLElement,
  params: LiveParamsDto,
  discovered: number[],
  callbacks: WaveformGridCallbacks,
): void {
  container.className = "glass-panel";

  const head = document.createElement("div");
  head.className = "panel-head";

  const titleGroup = document.createElement("div");
  titleGroup.className = "panel-title-group";
  titleGroup.appendChild(createIcon("waveform", 16));
  const title = document.createElement("h2");
  title.className = "panel-title";
  title.textContent = "Waveforms";
  titleGroup.appendChild(title);

  const hint = document.createElement("span");
  hint.className = "panel-subtitle";
  hint.textContent = "Tap any pad to feel pulse";
  head.append(titleGroup, hint);

  const bindings = document.createElement("div");
  bindings.className = "binding-row";
  bindings.append(
    buildBindingSelect("wf-light", "Light Impact", discovered, params.light_waveform_id, (id) =>
      callbacks.onBindingChange({ ...params, light_waveform_id: id }),
    ),
    buildBindingSelect("wf-heavy", "Heavy Impact", discovered, params.heavy_waveform_id, (id) =>
      callbacks.onBindingChange({ ...params, heavy_waveform_id: id }),
    ),
  );

  const ids = buildWaveformOptions(discovered, params.light_waveform_id)
    .filter((option) => option.supported)
    .map((option) => option.id);

  const grid = document.createElement("div");
  grid.className = "waveform-grid";
  for (const id of ids) {
    grid.appendChild(buildWaveformPad(id, params, callbacks.onTestPulse));
  }

  container.replaceChildren(head, bindings, grid);
}

function buildBindingSelect(
  id: string,
  labelText: string,
  discovered: number[],
  value: number,
  onPick: (id: number) => void,
): HTMLDivElement {
  const field = document.createElement("div");
  field.className = "field-group";

  const label = document.createElement("label");
  label.className = "field-label";
  label.htmlFor = id;
  label.textContent = labelText;

  const wrap = document.createElement("div");
  wrap.className = "select-wrap";

  const select = document.createElement("select");
  select.id = id;
  for (const option of buildWaveformOptions(discovered, value)) {
    const suffix = option.supported ? "" : " · unsupported";
    const padded = String(option.id).padStart(2, "0");
    select.add(new Option(`Waveform ${padded} (${formatWaveformHex(option.id)}${suffix})`, String(option.id)));
  }
  select.value = String(value);
  select.addEventListener("change", () => onPick(Number(select.value)));

  wrap.append(select, createIcon("chevron", 14));
  field.append(label, wrap);
  return field;
}

function buildWaveformPad(
  id: number,
  params: LiveParamsDto,
  onTestPulse: (waveformId: number) => void,
): HTMLButtonElement {
  const pad = document.createElement("button");
  pad.type = "button";
  const role = waveformRoleBadge(id, params);
  pad.className = role ? "wf-pad bound" : "wf-pad";
  pad.title = `Audition waveform ${id} (${formatWaveformHex(id)})`;
  pad.setAttribute("aria-label", `Test waveform ${id}`);

  const num = document.createElement("span");
  num.className = "wf-id";
  num.textContent = String(id).padStart(2, "0");

  const hex = document.createElement("span");
  hex.className = "wf-hex";
  hex.textContent = formatWaveformHex(id);

  pad.append(num, hex);
  if (role) {
    const tag = document.createElement("span");
    tag.className = "wf-role";
    tag.textContent = role;
    pad.appendChild(tag);
  }

  pad.addEventListener("click", () => {
    pad.classList.remove("firing");
    void pad.offsetWidth;
    pad.classList.add("firing");
    onTestPulse(id);
  });
  return pad;
}

import { formatWaveformHex } from "../state";
import type { LiveParamsDto } from "../types";

export interface WaveformGridCallbacks {
  onTestPulse: (waveformId: number) => void;
  onBindingChange: (next: LiveParamsDto) => void;
}

const FALLBACK_WAVEFORMS = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14];

export function renderWaveformGrid(
  container: HTMLElement,
  params: LiveParamsDto,
  discovered: number[],
  callbacks: WaveformGridCallbacks,
): void {
  container.className = "module";
  const title = document.createElement("h2");
  title.className = "module-title";
  title.textContent = "Firmware Waveforms & Audition";
  container.replaceChildren(title);
  const ids = discovered.length > 0 ? discovered : FALLBACK_WAVEFORMS;

  const bindings = document.createElement("div");
  bindings.className = "inline-row";
  bindings.style.marginBottom = "12px";

  const makeSelect = (
    labelText: string,
    value: number,
    onPick: (id: number) => void,
  ): HTMLElement => {
    const wrap = document.createElement("div");
    wrap.style.flex = "1";
    const label = document.createElement("span");
    label.className = "badge";
    label.textContent = labelText;
    const select = document.createElement("select");
    for (const id of ids) {
      select.add(new Option(`ID ${id} (${formatWaveformHex(id)})`, String(id)));
    }
    select.value = String(value);
    select.addEventListener("change", () => onPick(Number(select.value)));
    wrap.append(label, select);
    return wrap;
  };

  bindings.append(
    makeSelect("Light Impact", params.light_waveform_id, (id) =>
      callbacks.onBindingChange({ ...params, light_waveform_id: id }),
    ),
    makeSelect("Heavy Impact", params.heavy_waveform_id, (id) =>
      callbacks.onBindingChange({ ...params, heavy_waveform_id: id }),
    ),
  );
  container.appendChild(bindings);

  const grid = document.createElement("div");
  grid.className = "waveform-grid";
  for (const id of ids) {
    const pad = document.createElement("button");
    pad.type = "button";
    pad.className = "wf-pad";
    pad.textContent = `${id} · ${formatWaveformHex(id)}`;
    pad.title = `Test Pulse ${id}`;
    pad.addEventListener("click", () => {
      pad.classList.remove("firing");
      void pad.offsetWidth;
      pad.classList.add("firing");
      callbacks.onTestPulse(id);
    });
    grid.appendChild(pad);
  }
  container.appendChild(grid);
}

import "./styles.css";
import { renderDspRack } from "./components/dspRack";
import { renderHeader } from "./components/header";
import { renderProfileRack } from "./components/profileRack";
import { renderWaveformGrid } from "./components/waveformGrid";
import { api } from "./ipc";
import { debounce } from "./state";
import type {
  AudioTargetsDto,
  LiveParamsDto,
  ProfilesSnapshotDto,
  StatusSnapshot,
} from "./types";

const root = document.querySelector<HTMLDivElement>("#app");
if (!root) {
  throw new Error("missing #app mount element");
}

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className = "",
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  node.className = className;
  return node;
}

const headerEl = el("section");
const dspEl = el("section");
const wfEl = el("section");
const profileEl = el("section");
const toastEl = el("div", "badge");
const leftCol = el("div", "rack-column");
const grid = el("div", "rack-grid");
const shell = el("main", "rack-shell");
leftCol.append(dspEl, wfEl);
grid.append(leftCol, profileEl);
shell.append(headerEl, grid, toastEl);
root.appendChild(shell);

let status: StatusSnapshot | null = null;
let profiles: ProfilesSnapshotDto | null = null;
let audioTargets: AudioTargetsDto | null = null;
let draggingSlider = false;
let pendingRender = false;

function showError(err: unknown): void {
  toastEl.style.color = "var(--alert-vermilion)";
  toastEl.textContent = err instanceof Error ? err.message : String(err);
}

function guard<T>(action: Promise<T>, apply: (value: T) => void): void {
  void action.then(apply).catch(showError);
}

function applyStatus(next: StatusSnapshot): void {
  status = next;
  requestRender();
}

function toggleEngine(): void {
  guard(api.toggleEngine(), applyStatus);
}

function applyLiveParams(next: LiveParamsDto): void {
  if (status) {
    status = { ...status, live_params: next };
  }
  pushParams(next);
}

const pushParams = debounce((next: LiveParamsDto) => {
  guard(api.updateLiveParams(next), applyStatus);
}, 40);

function applyProfiles(action: Promise<ProfilesSnapshotDto>): void {
  const chain = action.then((next) => {
    profiles = next;
    return api.getStatus();
  });
  guard(chain, applyStatus);
}

function requestRender(): void {
  if (!status || !profiles || !audioTargets) {
    return;
  }
  const active = document.activeElement;
  const editing = active instanceof HTMLInputElement && profileEl.contains(active);
  if (draggingSlider || editing) {
    pendingRender = true;
    renderHeader(headerEl, status, { onToggleEngine: toggleEngine });
    return;
  }
  pendingRender = false;
  renderAll();
}

function renderAll(): void {
  if (!status || !profiles || !audioTargets) {
    return;
  }
  renderHeader(headerEl, status, { onToggleEngine: toggleEngine });
  renderDspRack(dspEl, status.live_params, audioTargets, {
    onParamsChange: applyLiveParams,
    onAudioTargetChange: (target) => {
      guard(api.setAudioTarget(target), (next) => {
        status = next;
        if (audioTargets) {
          audioTargets = { ...audioTargets, active_target: next.audio_target };
        }
        requestRender();
      });
    },
    onRefreshProcesses: () => {
      guard(api.listAudioTargets(), (next) => {
        audioTargets = next;
        requestRender();
      });
    },
  });
  renderWaveformGrid(wfEl, status.live_params, status.waveforms, {
    onTestPulse: (id) => {
      toastEl.textContent = "";
      void api.testWaveform(id).catch(showError);
    },
    onBindingChange: applyLiveParams,
  });
  renderProfileRack(profileEl, profiles, status.live_params, {
    onModeChange: (mode, selected) => applyProfiles(api.setProfileMode(mode, selected)),
    onSaveProfile: (profile) => applyProfiles(api.saveProfile(profile)),
    onDeleteProfile: (name) => applyProfiles(api.deleteProfile(name)),
  });
}

function handleStatus(next: StatusSnapshot): void {
  const profileChanged =
    status !== null &&
    (status.active_profile !== next.active_profile || status.active_mode !== next.active_mode);
  status = next;
  if (profileChanged) {
    guard(api.listProfiles(), (latest) => {
      profiles = latest;
      requestRender();
    });
  }
  requestRender();
}

function endSliderDrag(): void {
  if (!draggingSlider) {
    return;
  }
  draggingSlider = false;
  if (pendingRender) {
    requestRender();
  }
}

dspEl.addEventListener("pointerdown", (event) => {
  draggingSlider = event.target instanceof HTMLInputElement && event.target.type === "range";
});
dspEl.addEventListener("change", endSliderDrag);
window.addEventListener("pointerup", endSliderDrag);
window.addEventListener("pointercancel", endSliderDrag);
profileEl.addEventListener("focusout", () => {
  window.setTimeout(() => {
    if (pendingRender && !profileEl.contains(document.activeElement)) {
      requestRender();
    }
  }, 0);
});

async function bootstrap(): Promise<void> {
  [status, profiles, audioTargets] = await Promise.all([
    api.getStatus(),
    api.listProfiles(),
    api.listAudioTargets(),
  ]);
  renderAll();
  await api.onStatusChanged(handleStatus);
}

void bootstrap().catch(showError);

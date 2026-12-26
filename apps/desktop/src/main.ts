import type { UnlistenFn } from "@tauri-apps/api/event";
import "@fontsource-variable/geist";
import "./styles.css";
import { renderDspRack } from "./components/dspRack";
import { renderHeader } from "./components/header";
import { renderProfileRack } from "./components/profileRack";
import { renderWaveformGrid } from "./components/waveformGrid";
import { api } from "./ipc";
import {
  createDebouncer,
  shouldAcceptParamsReply,
  syncDraftFromSnapshots,
  type ProfileDraft,
} from "./state";
import type {
  AudioTargetDto,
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

const headerEl = el("header");
const dspEl = el("section");
const wfEl = el("section");
const profileEl = el("aside");
const toastEl = el("div", "toast-pill");
toastEl.setAttribute("role", "status");
toastEl.setAttribute("aria-live", "polite");

const leftCol = el("div", "primary-column");
const grid = el("div", "workspace-grid");
const shell = el("main", "app-shell");
leftCol.append(dspEl, wfEl);
grid.append(leftCol, profileEl);
shell.append(headerEl, grid, toastEl);
root.appendChild(shell);

let status: StatusSnapshot | null = null;
let profiles: ProfilesSnapshotDto | null = null;
let audioTargets: AudioTargetsDto | null = null;
let profileDraft: ProfileDraft = { name: "default", executables: "", dirty: false };
let paramsSeq = 0;
let unlisten: UnlistenFn | null = null;
let draggingSlider = false;
let pendingRender = false;

function clearToast(): void {
  toastEl.textContent = "";
}

function showError(err: unknown): void {
  toastEl.textContent = err instanceof Error ? err.message : String(err);
}

function guard<T>(action: Promise<T>, apply: (value: T) => void): void {
  void action
    .then((value) => {
      clearToast();
      apply(value);
    })
    .catch(showError);
}

function hasFocused(container: HTMLElement, selector: string): boolean {
  const active = document.activeElement;
  return (
    active instanceof HTMLElement && container.contains(active) && active.matches(selector)
  );
}

function syncDraft(activeProfileName: string): void {
  if (profiles) {
    profileDraft = syncDraftFromSnapshots(profileDraft, profiles, activeProfileName);
  }
}

function applyStatus(next: StatusSnapshot): void {
  status = next;
  if (audioTargets) {
    audioTargets = { ...audioTargets, active_target: next.audio_target };
  }
  syncDraft(next.active_profile);
  requestRender();
}

function toggleEngine(): void {
  guard(api.toggleEngine(), applyStatus);
}

const paramsDebouncer = createDebouncer<LiveParamsDto>((next) => {
  paramsSeq += 1;
  const seq = paramsSeq;
  void api
    .updateLiveParams(next)
    .then((updated) => {
      if (!shouldAcceptParamsReply(seq, paramsSeq)) {
        return;
      }
      clearToast();
      applyStatus(updated);
    })
    .catch(showError);
}, 40);

function applyLiveParams(next: LiveParamsDto): void {
  if (status) {
    status = { ...status, live_params: next };
  }
  paramsDebouncer.call(next);
}

function getLiveParams(): LiveParamsDto {
  paramsDebouncer.flush();
  if (!status) {
    throw new Error("live parameters unavailable");
  }
  return { ...status.live_params };
}

function applyProfiles(action: Promise<ProfilesSnapshotDto>, resetDraft: boolean): void {
  const chain = action.then((nextProfiles) => {
    profiles = nextProfiles;
    return api.getStatus();
  });
  guard(chain, (nextStatus) => {
    if (resetDraft) {
      profileDraft = { ...profileDraft, dirty: false };
    }
    applyStatus(nextStatus);
  });
}

function applyAudioTarget(target: AudioTargetDto): void {
  guard(api.setAudioTarget(target), applyStatus);
}

function refreshAudioTargets(): void {
  guard(api.listAudioTargets(), (next) => {
    audioTargets = next;
    requestRender();
  });
}

function renderHeaderRegion(): void {
  if (status) {
    renderHeader(headerEl, status, { onToggleEngine: toggleEngine });
  }
}

function renderDspRegion(): boolean {
  if (!status || !audioTargets) {
    return false;
  }
  if (draggingSlider || hasFocused(dspEl, 'input[type="range"], select')) {
    return true;
  }
  renderDspRack(dspEl, status.live_params, audioTargets, {
    onParamsChange: applyLiveParams,
    onAudioTargetChange: applyAudioTarget,
    onRefreshProcesses: refreshAudioTargets,
  });
  return false;
}

function renderWaveformRegion(): boolean {
  if (!status) {
    return false;
  }
  if (hasFocused(wfEl, "select")) {
    return true;
  }
  renderWaveformGrid(wfEl, status.live_params, status.waveforms, {
    onTestPulse: (id) => {
      guard(api.testWaveform(id), () => {});
    },
    onBindingChange: applyLiveParams,
  });
  return false;
}

function renderProfileRegion(): boolean {
  if (!status || !profiles) {
    return false;
  }
  if (profileDraft.dirty || hasFocused(profileEl, "input, select, textarea")) {
    return true;
  }
  renderProfileRack(profileEl, profiles, status.active_profile, profileDraft, {
    onModeChange: (mode, selected) => applyProfiles(api.setProfileMode(mode, selected), false),
    onSaveProfile: (profile) => applyProfiles(api.saveProfile(profile), true),
    onDeleteProfile: (name) => applyProfiles(api.deleteProfile(name), true),
    onDraftChange: (draft) => {
      profileDraft = draft;
    },
    onNewDraft: () => {
      profileDraft = { name: "", executables: "", dirty: true };
    },
    getLiveParams,
  });
  return false;
}

function requestRender(): void {
  if (!status || !profiles || !audioTargets) {
    return;
  }
  renderHeaderRegion();
  const dspDeferred = renderDspRegion();
  const waveformDeferred = renderWaveformRegion();
  const profileDeferred = renderProfileRegion();
  pendingRender = dspDeferred || waveformDeferred || profileDeferred;
}

function flushPendingRender(): void {
  if (pendingRender) {
    requestRender();
  }
}

function handleStatus(next: StatusSnapshot): void {
  const profileChanged =
    status !== null &&
    (status.active_profile !== next.active_profile || status.active_mode !== next.active_mode);
  applyStatus(next);
  if (profileChanged) {
    guard(api.listProfiles(), (latest) => {
      profiles = latest;
      if (status) {
        profileDraft = syncDraftFromSnapshots(profileDraft, profiles, status.active_profile);
      }
      requestRender();
    });
  }
}

function endSliderDrag(): void {
  if (!draggingSlider) {
    return;
  }
  draggingSlider = false;
  flushPendingRender();
}

dspEl.addEventListener("pointerdown", (event) => {
  draggingSlider = event.target instanceof HTMLInputElement && event.target.type === "range";
});
dspEl.addEventListener("change", endSliderDrag);
window.addEventListener("pointerup", endSliderDrag);
window.addEventListener("pointercancel", endSliderDrag);
document.addEventListener("click", flushPendingRender);
document.addEventListener("keyup", (event) => {
  if (event.key === "Tab") {
    flushPendingRender();
  }
});

function cleanupSubscription(): void {
  if (unlisten) {
    unlisten();
    unlisten = null;
  }
}

window.addEventListener("pagehide", cleanupSubscription);
window.addEventListener("beforeunload", cleanupSubscription);

async function bootstrap(): Promise<void> {
  unlisten = await api.onStatusChanged(handleStatus);
  const [initialStatus, initialProfiles, targets] = await Promise.all([
    api.getStatus(),
    api.listProfiles(),
    api.listAudioTargets(),
  ]);
  profiles = initialProfiles;
  audioTargets = targets;
  syncDraft(initialStatus.active_profile);
  applyStatus(initialStatus);
}

void bootstrap().catch(showError);

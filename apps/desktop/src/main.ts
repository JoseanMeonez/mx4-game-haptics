import type { UnlistenFn } from "@tauri-apps/api/event";
import "@fontsource-variable/geist";
import "./styles.css";
import { renderDspRack } from "./components/dspRack";
import { renderProfileRack } from "./components/profileRack";
import { renderAlertBanner, renderSidebar, type NavTab } from "./components/sidebar";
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

const sidebarEl = el("aside");
const alertEl = el("div", "alert-host");
const stageEl = el("section");
const mainCol = el("main", "main-stage");
const toastEl = el("div", "toast-pill");
toastEl.setAttribute("role", "status");
toastEl.setAttribute("aria-live", "polite");

const shell = el("div", "app-shell");
mainCol.append(alertEl, stageEl);
shell.append(sidebarEl, mainCol, toastEl);
root.appendChild(shell);

const COLLAPSE_KEY = "mx4.sidebarCollapsed";

function readCollapsedPref(): boolean {
  try {
    return window.localStorage.getItem(COLLAPSE_KEY) === "1";
  } catch {
    return false;
  }
}

function writeCollapsedPref(collapsed: boolean): void {
  try {
    window.localStorage.setItem(COLLAPSE_KEY, collapsed ? "1" : "0");
  } catch {
    // Ignore storage errors in restricted webview contexts.
  }
}

let activeTab: NavTab = "response";
let sidebarCollapsed = readCollapsedPref();
let status: StatusSnapshot | null = null;
let profiles: ProfilesSnapshotDto | null = null;
let audioTargets: AudioTargetsDto | null = null;
let profileDraft: ProfileDraft = { name: "default", executables: "", dirty: false };
let paramsSeq = 0;
let unlisten: UnlistenFn | null = null;
let draggingSlider = false;
let pendingRender = false;
let lastSidebarSig = "";
let lastWarning: string | null | undefined = undefined;

shell.classList.toggle("sidebar-collapsed", sidebarCollapsed);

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
  requestRender(false);
}

function toggleEngine(): void {
  guard(api.toggleEngine(), applyStatus);
}

function toggleSidebarCollapse(): void {
  sidebarCollapsed = !sidebarCollapsed;
  writeCollapsedPref(sidebarCollapsed);
  shell.classList.toggle("sidebar-collapsed", sidebarCollapsed);
  renderSidebarRegion(true);
}

function selectTab(nextTab: NavTab): void {
  if (nextTab === activeTab) {
    return;
  }
  if (activeTab === "response") {
    paramsDebouncer.flush();
  }
  draggingSlider = false;
  activeTab = nextTab;
  requestRender(true);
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
    requestRender(true);
  });
}

function renderSidebarRegion(force: boolean): void {
  if (!status) {
    return;
  }
  const sig = `${status.connected}|${status.transport ?? ""}|${status.live_params.enabled}|${activeTab}|${sidebarCollapsed}`;
  if (force || sig !== lastSidebarSig) {
    lastSidebarSig = sig;
    renderSidebar(sidebarEl, status, activeTab, sidebarCollapsed, {
      onSelectTab: selectTab,
      onToggleEngine: toggleEngine,
      onToggleCollapse: toggleSidebarCollapse,
    });
  }
  if (force || status.permission_warning !== lastWarning) {
    lastWarning = status.permission_warning;
    renderAlertBanner(alertEl, status.permission_warning);
  }
}

function renderStageRegion(force: boolean): boolean {
  if (!status || !profiles || !audioTargets) {
    return false;
  }
  if (activeTab === "response") {
    if (!force && (draggingSlider || hasFocused(stageEl, 'input[type="range"], select'))) {
      return true;
    }
    renderDspRack(stageEl, status.live_params, audioTargets, {
      onParamsChange: applyLiveParams,
      onAudioTargetChange: applyAudioTarget,
      onRefreshProcesses: refreshAudioTargets,
    });
    return false;
  }
  if (activeTab === "waveforms") {
    if (!force && hasFocused(stageEl, "select")) {
      return true;
    }
    renderWaveformGrid(stageEl, status.live_params, status.waveforms, {
      onTestPulse: (id) => {
        guard(api.testWaveform(id), () => {});
      },
      onBindingChange: applyLiveParams,
    });
    return false;
  }
  if (!force && (profileDraft.dirty || hasFocused(stageEl, "input, select, textarea"))) {
    return true;
  }
  renderProfileRack(stageEl, profiles, status.active_profile, profileDraft, {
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

function requestRender(force: boolean): void {
  if (!status || !profiles || !audioTargets) {
    return;
  }
  renderSidebarRegion(force);
  pendingRender = renderStageRegion(force);
}

function flushPendingRender(): void {
  if (pendingRender) {
    requestRender(false);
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
      requestRender(false);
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

stageEl.addEventListener("pointerdown", (event) => {
  draggingSlider = event.target instanceof HTMLInputElement && event.target.type === "range";
});
stageEl.addEventListener("change", endSliderDrag);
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

import type { StatusSnapshot } from "../types";
import { createIcon, type IconName } from "./icons";

export type NavTab = "response" | "waveforms" | "profiles";

interface NavItem {
  id: NavTab;
  label: string;
  icon: IconName;
}

const NAV_ITEMS: readonly NavItem[] = [
  { id: "response", label: "Response", icon: "sliders" },
  { id: "waveforms", label: "Waveforms", icon: "waveform" },
  { id: "profiles", label: "Profiles", icon: "layers" },
];

export interface SidebarCallbacks {
  onSelectTab: (tab: NavTab) => void;
  onToggleEngine: () => void;
  onToggleCollapse: () => void;
}

export function renderSidebar(
  container: HTMLElement,
  status: StatusSnapshot,
  activeTab: NavTab,
  collapsed: boolean,
  callbacks: SidebarCallbacks,
): void {
  container.className = collapsed ? "glass-panel sidebar collapsed" : "glass-panel sidebar";

  const top = document.createElement("div");
  top.className = "sidebar-top";
  if (!collapsed) {
    const title = document.createElement("h1");
    title.className = "sidebar-title";
    title.textContent = "MX4";
    top.appendChild(title);
  }

  const collapseBtn = document.createElement("button");
  collapseBtn.type = "button";
  collapseBtn.className = "collapse-btn";
  collapseBtn.setAttribute("aria-expanded", String(!collapsed));
  collapseBtn.setAttribute("aria-label", collapsed ? "Expand sidebar" : "Collapse sidebar");
  collapseBtn.title = collapsed ? "Expand sidebar" : "Collapse sidebar";
  collapseBtn.appendChild(createIcon("sidebar", 16));
  collapseBtn.addEventListener("click", callbacks.onToggleCollapse);
  top.appendChild(collapseBtn);

  const nav = document.createElement("nav");
  nav.className = "side-nav";
  nav.setAttribute("aria-label", "Main navigation");
  for (const item of NAV_ITEMS) {
    const active = item.id === activeTab;
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = active ? "nav-item active" : "nav-item";
    btn.setAttribute("aria-current", active ? "page" : "false");
    btn.setAttribute("aria-label", item.label);
    btn.title = item.label;
    btn.appendChild(createIcon(item.icon, 16));
    if (!collapsed) {
      const text = document.createElement("span");
      text.className = "nav-label";
      text.textContent = item.label;
      btn.appendChild(text);
    }
    btn.addEventListener("click", () => callbacks.onSelectTab(item.id));
    nav.appendChild(btn);
  }

  const footer = document.createElement("div");
  footer.className = "sidebar-footer";
  footer.append(
    buildConnectionChip(status, collapsed),
    buildEngineSwitch(status.live_params.enabled, collapsed, callbacks),
  );

  container.replaceChildren(top, nav, footer);
}

export function renderAlertBanner(container: HTMLElement, warning: string | null): void {
  if (!warning) {
    container.replaceChildren();
    container.className = "alert-host";
    return;
  }
  container.className = "alert-host";
  const warn = document.createElement("div");
  warn.className = "alert-strip";
  warn.setAttribute("role", "alert");

  const lead = document.createElement("div");
  lead.className = "alert-lead";
  lead.appendChild(createIcon("alert", 15));
  const text = document.createElement("span");
  text.textContent = warning;
  lead.appendChild(text);

  const copyBtn = document.createElement("button");
  copyBtn.type = "button";
  copyBtn.className = "glass-btn compact";
  copyBtn.append(createIcon("copy", 13), document.createTextNode("Copy"));
  copyBtn.addEventListener("click", () => {
    void navigator.clipboard?.writeText(warning);
    copyBtn.replaceChildren(createIcon("copy", 13), document.createTextNode("Copied"));
    setTimeout(() => {
      copyBtn.replaceChildren(createIcon("copy", 13), document.createTextNode("Copy"));
    }, 1500);
  });

  warn.append(lead, copyBtn);
  container.replaceChildren(warn);
}

function formatTransportText(connected: boolean, transport: string | null): string {
  if (!connected) {
    return "Disconnected";
  }
  if (transport === "Bluetooth LE") {
    return "Bluetooth";
  }
  if (transport === "Logi Bolt") {
    return "Logi Bolt";
  }
  return transport ?? "Connected";
}

function buildConnectionChip(status: StatusSnapshot, collapsed: boolean): HTMLDivElement {
  const text = formatTransportText(status.connected, status.transport);
  const chip = document.createElement("div");
  chip.className = collapsed ? "conn-chip compact" : "conn-chip";
  chip.title = text;

  const dot = document.createElement("span");
  dot.className = status.connected ? "status-dot ok" : "status-dot off";
  dot.setAttribute("aria-hidden", "true");
  chip.appendChild(dot);

  if (status.connected && status.transport === "Bluetooth LE") {
    chip.appendChild(createIcon("bluetooth", 14));
  } else if (status.connected && status.transport === "Logi Bolt") {
    chip.appendChild(createIcon("bolt", 14));
  }

  if (!collapsed) {
    const label = document.createElement("span");
    label.className = "conn-label";
    label.textContent = text;
    chip.appendChild(label);
  }
  return chip;
}

function buildEngineSwitch(
  enabled: boolean,
  collapsed: boolean,
  callbacks: SidebarCallbacks,
): HTMLButtonElement {
  const btn = document.createElement("button");
  btn.type = "button";
  const baseClass = enabled ? "power-switch active" : "power-switch";
  btn.className = collapsed ? `${baseClass} compact` : baseClass;
  btn.setAttribute("role", "switch");
  btn.setAttribute("aria-checked", String(enabled));
  btn.setAttribute("aria-label", enabled ? "Pause haptics engine" : "Enable haptics engine");
  btn.title = enabled ? "Engine Active" : "Engine Paused";

  if (!collapsed) {
    const label = document.createElement("span");
    label.className = "power-label";
    label.textContent = enabled ? "Active" : "Paused";
    btn.appendChild(label);
  }

  const track = document.createElement("span");
  track.className = "switch-track";
  track.setAttribute("aria-hidden", "true");

  const knob = document.createElement("span");
  knob.className = "switch-knob";
  track.appendChild(knob);

  btn.appendChild(track);
  btn.addEventListener("click", callbacks.onToggleEngine);
  return btn;
}

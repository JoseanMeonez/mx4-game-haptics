import type { StatusSnapshot } from "../types";
import { createIcon } from "./icons";

export type NavTab = "response" | "waveforms" | "profiles";

interface NavItem {
  id: NavTab;
  label: string;
}

const NAV_ITEMS: readonly NavItem[] = [
  { id: "response", label: "Response" },
  { id: "waveforms", label: "Waveforms" },
  { id: "profiles", label: "Profiles" },
];

export interface SidebarCallbacks {
  onSelectTab: (tab: NavTab) => void;
  onToggleEngine: () => void;
}

export function renderSidebar(
  container: HTMLElement,
  status: StatusSnapshot,
  activeTab: NavTab,
  callbacks: SidebarCallbacks,
): void {
  container.className = "glass-panel sidebar";

  const brand = document.createElement("div");
  brand.className = "sidebar-brand";
  const title = document.createElement("h1");
  title.textContent = "MX4 Haptics";
  brand.appendChild(title);

  const nav = document.createElement("nav");
  nav.className = "side-nav";
  nav.setAttribute("aria-label", "Main navigation");
  for (const item of NAV_ITEMS) {
    const active = item.id === activeTab;
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = active ? "nav-item active" : "nav-item";
    btn.setAttribute("aria-current", active ? "page" : "false");
    btn.textContent = item.label;
    btn.addEventListener("click", () => callbacks.onSelectTab(item.id));
    nav.appendChild(btn);
  }

  const footer = document.createElement("div");
  footer.className = "sidebar-footer";
  footer.append(buildConnectionChip(status), buildEngineSwitch(status.live_params.enabled, callbacks));

  container.replaceChildren(brand, nav, footer);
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

function buildConnectionChip(status: StatusSnapshot): HTMLDivElement {
  const chip = document.createElement("div");
  chip.className = "conn-chip";

  const dot = document.createElement("span");
  dot.className = status.connected ? "status-dot ok" : "status-dot off";
  dot.setAttribute("aria-hidden", "true");
  chip.appendChild(dot);

  if (status.connected && status.transport === "Bluetooth LE") {
    chip.appendChild(createIcon("bluetooth", 14));
  } else if (status.connected && status.transport === "Logi Bolt") {
    chip.appendChild(createIcon("bolt", 14));
  }

  const label = document.createElement("span");
  label.textContent = formatTransportText(status.connected, status.transport);
  chip.appendChild(label);
  return chip;
}

function buildEngineSwitch(enabled: boolean, callbacks: SidebarCallbacks): HTMLButtonElement {
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = enabled ? "power-switch active" : "power-switch";
  btn.setAttribute("role", "switch");
  btn.setAttribute("aria-checked", String(enabled));
  btn.setAttribute("aria-label", enabled ? "Pause haptics engine" : "Enable haptics engine");

  const label = document.createElement("span");
  label.className = "power-label";
  label.textContent = enabled ? "Active" : "Paused";

  const track = document.createElement("span");
  track.className = "switch-track";
  track.setAttribute("aria-hidden", "true");

  const knob = document.createElement("span");
  knob.className = "switch-knob";
  track.appendChild(knob);

  btn.append(label, track);
  btn.addEventListener("click", callbacks.onToggleEngine);
  return btn;
}

import type { StatusSnapshot } from "../types";
import { createIcon } from "./icons";

export interface HeaderCallbacks {
  onToggleEngine: () => void;
}

export function renderHeader(
  container: HTMLElement,
  status: StatusSnapshot,
  callbacks: HeaderCallbacks,
): void {
  container.className = "glass-panel top-bar";

  const row = document.createElement("div");
  row.className = "top-bar-row";
  row.append(buildBrand(status), buildEngineSwitch(status.live_params.enabled, callbacks));

  container.replaceChildren(row);
  if (status.permission_warning) {
    container.appendChild(buildWarningBanner(status.permission_warning));
  }
}

function formatSimpleStatus(connected: boolean, transport: string | null): string {
  if (!connected) {
    return "Disconnected";
  }
  if (transport === "Bluetooth LE") {
    return "BLE";
  }
  if (transport === "Logi Bolt") {
    return "Logi Bolt";
  }
  return transport ?? "Connected";
}

function buildBrand(status: StatusSnapshot): HTMLDivElement {
  const brand = document.createElement("div");
  brand.className = "brand-inline";

  const title = document.createElement("h1");
  title.textContent = "MX4 Haptics";

  const conn = document.createElement("div");
  conn.className = "conn-status";

  const dot = document.createElement("span");
  dot.className = status.connected ? "status-dot ok" : "status-dot off";
  dot.setAttribute("aria-hidden", "true");

  const label = document.createElement("span");
  label.textContent = formatSimpleStatus(status.connected, status.transport);

  conn.append(dot, label);
  brand.append(title, conn);
  return brand;
}

function buildEngineSwitch(enabled: boolean, callbacks: HeaderCallbacks): HTMLButtonElement {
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

function buildWarningBanner(warning: string): HTMLDivElement {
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
  return warn;
}

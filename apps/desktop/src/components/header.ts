import { formatConnectionLabel } from "../state";
import type { StatusSnapshot } from "../types";

export interface HeaderCallbacks {
  onToggleEngine: () => void;
}

export function renderHeader(
  container: HTMLElement,
  status: StatusSnapshot,
  callbacks: HeaderCallbacks,
): void {
  container.className = "module";
  const connText = formatConnectionLabel(status.connected, status.transport);
  const pillClass = status.connected ? "pill ok" : "pill off";
  const toggleLabel = status.live_params.enabled ? "Pause Engine" : "Enable Engine";
  const toggleClass = status.live_params.enabled ? "btn primary" : "btn";
  const fgText = status.foreground_app ?? "—";

  const bar = document.createElement("div");
  bar.className = "telemetry-bar";

  const brand = document.createElement("div");
  brand.className = "brand-mark";
  const title = document.createElement("h1");
  title.textContent = "MX4 Game Haptics";
  const tag = document.createElement("span");
  tag.className = "badge";
  tag.textContent = "HID++ 0x19b0 · 125 Hz Direct";
  brand.append(title, tag);

  const meta = document.createElement("div");
  meta.className = "telemetry-meta";
  meta.append(
    buildPill(connText, pillClass),
    buildPill(`Profile: ${status.active_profile} (${status.active_mode})`),
    buildPill(`App: ${fgText}`),
  );

  const toggle = document.createElement("button");
  toggle.type = "button";
  toggle.className = toggleClass;
  toggle.textContent = toggleLabel;
  toggle.addEventListener("click", callbacks.onToggleEngine);
  meta.appendChild(toggle);

  bar.append(brand, meta);
  container.replaceChildren(bar);

  if (status.permission_warning) {
    container.appendChild(buildWarningBanner(status.permission_warning));
  }
}

function buildPill(text: string, className = "pill"): HTMLSpanElement {
  const pill = document.createElement("span");
  pill.className = className;
  pill.textContent = text;
  return pill;
}

function buildWarningBanner(warning: string): HTMLDivElement {
  const warn = document.createElement("div");
  warn.className = "warning-banner";
  const text = document.createElement("span");
  text.textContent = warning;
  const copyBtn = document.createElement("button");
  copyBtn.type = "button";
  copyBtn.className = "btn";
  copyBtn.textContent = "Copy";
  copyBtn.addEventListener("click", () => {
    void navigator.clipboard?.writeText(warning);
  });
  warn.append(text, copyBtn);
  return warn;
}

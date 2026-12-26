const SVG_NS = "http://www.w3.org/2000/svg";

export type IconName =
  | "sliders"
  | "waveform"
  | "layers"
  | "sidebar"
  | "bluetooth"
  | "bolt"
  | "refresh"
  | "chevron"
  | "alert"
  | "copy";

const ICON_PATHS: Record<IconName, readonly string[]> = {
  sliders: [
    "M4 7h8",
    "M16 7h4",
    "M12 5v4",
    "M4 12h4",
    "M12 12h8",
    "M8 10v4",
    "M4 17h11",
    "M19 17h1",
    "M15 15v4",
  ],
  waveform: ["M4 10v4", "M8 7v10", "M12 4v16", "M16 7v10", "M20 10v4"],
  layers: [
    "M12 4 3.5 8.5 12 13l8.5-4.5L12 4Z",
    "M3.5 12.5 12 17l8.5-4.5",
    "M3.5 16.5 12 21l8.5-4.5",
  ],
  sidebar: [
    "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Z",
    "M9 4v16",
  ],
  bluetooth: ["M6.5 6.5 17.5 17.5 12 22V2l5.5 4.5-11 11"],
  bolt: ["M13 2 4.5 13H12l-1 9 8.5-11H12l1-9Z"],
  refresh: ["M20 12a8 8 0 1 1-2.34-5.66", "M20 4v5h-5"],
  chevron: ["M6 9l6 6 6-6"],
  alert: [
    "M12 9v4",
    "M12 16.5h.01",
    "M10.3 4.4 2.8 17.5a2 2 0 0 0 1.7 3h15a2 2 0 0 0 1.7-3L13.7 4.4a2 2 0 0 0-3.4 0Z",
  ],
  copy: ["M9 9h10v10H9z", "M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1"],
};

export function createIcon(name: IconName, size = 16): SVGSVGElement {
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("width", String(size));
  svg.setAttribute("height", String(size));
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "1.75");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  svg.setAttribute("aria-hidden", "true");
  svg.classList.add("ui-icon");

  for (const d of ICON_PATHS[name]) {
    const path = document.createElementNS(SVG_NS, "path");
    path.setAttribute("d", d);
    svg.appendChild(path);
  }
  return svg;
}

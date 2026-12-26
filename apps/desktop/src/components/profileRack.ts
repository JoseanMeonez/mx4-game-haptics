import { formatExecutableList, parseExecutableList, validateProfileDraft } from "../state";
import type { LiveParamsDto, ProfileDto, ProfileModeDto, ProfilesSnapshotDto } from "../types";

export interface ProfileRackCallbacks {
  onModeChange: (mode: ProfileModeDto, selected: string | null) => void;
  onSaveProfile: (profile: ProfileDto) => void;
  onDeleteProfile: (name: string) => void;
}

export function renderProfileRack(
  container: HTMLElement,
  snapshot: ProfilesSnapshotDto,
  liveParams: LiveParamsDto,
  callbacks: ProfileRackCallbacks,
): void {
  container.className = "module";
  const title = document.createElement("h2");
  title.className = "module-title";
  title.textContent = "Profiles";
  container.replaceChildren(title);

  const modeRow = document.createElement("div");
  modeRow.className = "inline-row";
  for (const mode of ["auto", "manual"] as const) {
    modeRow.appendChild(
      createButton(
        mode === "auto" ? "Auto Match" : "Manual",
        snapshot.active_mode === mode ? "btn primary" : "btn",
        () => callbacks.onModeChange(mode, mode === "manual" ? snapshot.selected_profile : null),
      ),
    );
  }
  container.appendChild(modeRow);

  const selected =
    snapshot.profiles.find((profile) => profile.name === snapshot.selected_profile) ??
    snapshot.profiles[0];
  const nameInput = createTextInput("profile name (e.g. cs2)", selected?.name ?? "default");
  const exeInput = createTextInput(
    "cs2.exe, cs2",
    formatExecutableList(selected?.match_executables ?? []),
  );
  container.appendChild(buildProfileList(snapshot, nameInput, exeInput, callbacks));

  const errorBox = createBadge("var(--alert-vermilion)");
  const saveBtn = createButton("Save Profile", "btn primary", () => {
    const executables = parseExecutableList(exeInput.value);
    const error = validateProfileDraft(nameInput.value, executables);
    if (error) {
      errorBox.textContent = error;
      return;
    }
    errorBox.textContent = "";
    callbacks.onSaveProfile({
      name: nameInput.value.trim(),
      match_executables: executables,
      dsp: { ...liveParams },
    });
  });

  const delBtn = createButton("Delete", "btn danger", () => {
    const name = nameInput.value.trim();
    if (isDeletable(name, snapshot)) {
      callbacks.onDeleteProfile(name);
    }
  });
  const syncDeleteState = () => {
    delBtn.disabled = !isDeletable(nameInput.value.trim(), snapshot);
  };
  nameInput.addEventListener("input", syncDeleteState);
  syncDeleteState();

  const newBtn = createButton("New", "btn", () => {
    nameInput.value = "";
    exeInput.value = "";
    errorBox.textContent = "";
    syncDeleteState();
    nameInput.focus();
  });

  const actions = document.createElement("div");
  actions.className = "inline-row";
  actions.append(saveBtn, newBtn, delBtn);
  const form = document.createElement("div");
  form.className = "control-row";
  form.append(nameInput, exeInput, actions, errorBox);
  container.appendChild(form);
}

function isDeletable(name: string, snapshot: ProfilesSnapshotDto): boolean {
  return name !== "default" && snapshot.profiles.some((profile) => profile.name === name);
}

function createTextInput(placeholder: string, value: string): HTMLInputElement {
  const input = document.createElement("input");
  input.type = "text";
  input.placeholder = placeholder;
  input.value = value;
  return input;
}

function createBadge(color: string): HTMLSpanElement {
  const badge = document.createElement("span");
  badge.className = "badge";
  badge.style.color = color;
  return badge;
}

function createButton(label: string, className: string, onClick: () => void): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = className;
  button.textContent = label;
  button.addEventListener("click", onClick);
  return button;
}

function buildProfileList(
  snapshot: ProfilesSnapshotDto,
  nameInput: HTMLInputElement,
  exeInput: HTMLInputElement,
  callbacks: ProfileRackCallbacks,
): HTMLDivElement {
  const list = document.createElement("div");
  list.className = "profile-list";
  for (const profile of snapshot.profiles) {
    const row = document.createElement("button");
    row.type = "button";
    row.className =
      profile.name === snapshot.selected_profile ? "profile-item active" : "profile-item";
    const nameSpan = document.createElement("span");
    nameSpan.textContent = profile.name;
    const badge = document.createElement("span");
    badge.className = "badge";
    badge.textContent =
      profile.name === "default" ? "locked" : `${profile.match_executables.length} exe`;
    row.append(nameSpan, badge);
    row.addEventListener("click", () => {
      nameInput.value = profile.name;
      exeInput.value = formatExecutableList(profile.match_executables);
      nameInput.dispatchEvent(new Event("input"));
      callbacks.onModeChange("manual", profile.name);
    });
    list.appendChild(row);
  }
  return list;
}

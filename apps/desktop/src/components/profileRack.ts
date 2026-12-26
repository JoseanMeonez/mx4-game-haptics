import {
  formatExecutableList,
  parseExecutableList,
  validateProfileDraft,
  type ProfileDraft,
} from "../state";
import type { LiveParamsDto, ProfileDto, ProfileModeDto, ProfilesSnapshotDto } from "../types";
import { createIcon } from "./icons";

export interface ProfileRackCallbacks {
  onModeChange: (mode: ProfileModeDto, selected: string | null) => void;
  onSaveProfile: (profile: ProfileDto) => void;
  onDeleteProfile: (name: string) => void;
  onDraftChange: (draft: ProfileDraft) => void;
  onNewDraft: () => void;
  getLiveParams: () => LiveParamsDto;
}

export function renderProfileRack(
  container: HTMLElement,
  snapshot: ProfilesSnapshotDto,
  activeProfileName: string,
  draft: ProfileDraft,
  callbacks: ProfileRackCallbacks,
): void {
  container.className = "glass-panel profile-panel";

  const head = document.createElement("div");
  head.className = "panel-head";

  const titleGroup = document.createElement("div");
  titleGroup.className = "panel-title-group";
  titleGroup.appendChild(createIcon("layers", 16));
  const title = document.createElement("h2");
  title.className = "panel-title";
  title.textContent = "Profiles";
  titleGroup.appendChild(title);

  head.append(titleGroup, buildModeSwitch(snapshot, callbacks));

  const nameInput = createTextInput("profile-name-input", "e.g. cs2", draft.name);
  const exeInput = createTextInput("profile-exe-input", "cs2.exe, valorant.exe", draft.executables);
  const errorBox = document.createElement("p");
  errorBox.className = "field-error";
  errorBox.setAttribute("role", "alert");

  const delBtn = buildActionButton("Delete", "glass-btn danger", "trash", () => {
    const name = nameInput.value.trim();
    if (isDeletable(name, snapshot)) {
      callbacks.onDeleteProfile(name);
    }
  });

  const syncDeleteState = () => {
    delBtn.disabled = !isDeletable(nameInput.value.trim(), snapshot);
  };
  const propagateDraft = (dirty: boolean): void => {
    callbacks.onDraftChange({
      name: nameInput.value,
      executables: exeInput.value,
      dirty,
    });
  };

  const list = buildProfileList(
    snapshot,
    activeProfileName,
    nameInput,
    exeInput,
    callbacks,
    syncDeleteState,
  );

  nameInput.addEventListener("input", () => {
    propagateDraft(true);
    syncDeleteState();
  });
  exeInput.addEventListener("input", () => propagateDraft(true));
  syncDeleteState();

  const saveBtn = document.createElement("button");
  saveBtn.type = "button";
  saveBtn.className = "glass-btn primary";
  saveBtn.textContent = "Save";
  saveBtn.addEventListener("click", () => {
    const executables = parseExecutableList(exeInput.value);
    const error = validateProfileDraft(nameInput.value, executables);
    if (error) {
      errorBox.textContent = error;
      nameInput.focus();
      return;
    }
    errorBox.textContent = "";
    callbacks.onSaveProfile({
      name: nameInput.value.trim(),
      match_executables: executables,
      dsp: { ...callbacks.getLiveParams() },
    });
  });

  const newBtn = buildActionButton("New", "glass-btn", "plus", () => {
    nameInput.value = "";
    exeInput.value = "";
    errorBox.textContent = "";
    syncDeleteState();
    callbacks.onNewDraft();
    nameInput.focus();
  });

  const divider = document.createElement("hr");
  divider.className = "panel-divider";

  const form = document.createElement("div");
  form.className = "profile-form";
  form.append(
    wrapField("profile-name-input", "Profile Name", nameInput),
    wrapField(
      "profile-exe-input",
      "Match Executables",
      exeInput,
      "Comma-separated executable names for Auto mode.",
    ),
    buildActionRow(saveBtn, newBtn, delBtn),
    errorBox,
  );

  container.replaceChildren(head, list, divider, form);
}

function buildModeSwitch(
  snapshot: ProfilesSnapshotDto,
  callbacks: ProfileRackCallbacks,
): HTMLDivElement {
  const seg = document.createElement("div");
  seg.className = "segmented";
  seg.setAttribute("role", "group");
  seg.setAttribute("aria-label", "Profile switching mode");

  for (const mode of ["auto", "manual"] as const) {
    const btn = document.createElement("button");
    btn.type = "button";
    const active = snapshot.active_mode === mode;
    btn.className = active ? "seg-btn active" : "seg-btn";
    btn.setAttribute("aria-pressed", String(active));
    btn.textContent = mode === "auto" ? "Auto" : "Manual";
    btn.addEventListener("click", () =>
      callbacks.onModeChange(mode, mode === "manual" ? snapshot.selected_profile : null),
    );
    seg.appendChild(btn);
  }
  return seg;
}

function isDeletable(name: string, snapshot: ProfilesSnapshotDto): boolean {
  return name !== "default" && snapshot.profiles.some((profile) => profile.name === name);
}

function createTextInput(id: string, placeholder: string, value: string): HTMLInputElement {
  const input = document.createElement("input");
  input.id = id;
  input.type = "text";
  input.className = "glass-input";
  input.placeholder = placeholder;
  input.value = value;
  input.autocomplete = "off";
  input.spellcheck = false;
  return input;
}

function wrapField(
  forId: string,
  labelText: string,
  input: HTMLInputElement,
  hintText?: string,
): HTMLDivElement {
  const group = document.createElement("div");
  group.className = "field-group";

  const label = document.createElement("label");
  label.className = "field-label";
  label.htmlFor = forId;
  label.textContent = labelText;
  group.append(label, input);

  if (hintText) {
    const hint = document.createElement("span");
    hint.className = "field-hint";
    hint.textContent = hintText;
    group.appendChild(hint);
  }
  return group;
}

function buildActionButton(
  label: string,
  className: string,
  iconName: "plus" | "trash",
  onClick: () => void,
): HTMLButtonElement {
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = className;
  btn.append(createIcon(iconName, 14), document.createTextNode(label));
  btn.addEventListener("click", onClick);
  return btn;
}

function buildActionRow(
  saveBtn: HTMLButtonElement,
  newBtn: HTMLButtonElement,
  delBtn: HTMLButtonElement,
): HTMLDivElement {
  const row = document.createElement("div");
  row.className = "form-actions";
  const left = document.createElement("div");
  left.className = "form-actions-lead";
  left.append(saveBtn, newBtn);
  row.append(left, delBtn);
  return row;
}

function buildProfileList(
  snapshot: ProfilesSnapshotDto,
  activeProfileName: string,
  nameInput: HTMLInputElement,
  exeInput: HTMLInputElement,
  callbacks: ProfileRackCallbacks,
  syncDeleteState: () => void,
): HTMLDivElement {
  const list = document.createElement("div");
  list.className = "profile-list";
  const highlighted =
    snapshot.active_mode === "auto" ? activeProfileName : snapshot.selected_profile;

  for (const profile of snapshot.profiles) {
    const isActive = profile.name === highlighted;
    const row = document.createElement("button");
    row.type = "button";
    row.className = isActive ? "profile-item active" : "profile-item";
    row.setAttribute("aria-pressed", String(isActive));

    const left = document.createElement("span");
    left.className = "profile-name";
    if (isActive) {
      const dot = document.createElement("span");
      dot.className = "active-dot";
      dot.setAttribute("aria-hidden", "true");
      left.appendChild(dot);
    }
    left.appendChild(document.createTextNode(profile.name));

    const meta = document.createElement("span");
    meta.className = "profile-meta";
    meta.textContent =
      profile.name === "default"
        ? "Default"
        : `${profile.match_executables.length} app${profile.match_executables.length === 1 ? "" : "s"}`;

    row.append(left, meta);
    row.addEventListener("click", () => {
      nameInput.value = profile.name;
      exeInput.value = formatExecutableList(profile.match_executables);
      callbacks.onDraftChange({
        name: nameInput.value,
        executables: exeInput.value,
        dirty: false,
      });
      syncDeleteState();
      callbacks.onModeChange("manual", profile.name);
    });
    list.appendChild(row);
  }
  return list;
}

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AudioTargetDto,
  AudioTargetsDto,
  LiveParamsDto,
  ProfileDto,
  ProfileModeDto,
  ProfilesSnapshotDto,
  StatusSnapshot,
} from "./types";

export const api = {
  getStatus: (): Promise<StatusSnapshot> => invoke("get_status"),
  testWaveform: (waveformId: number): Promise<void> =>
    invoke("test_waveform", { waveformId }),
  updateLiveParams: (params: LiveParamsDto): Promise<StatusSnapshot> =>
    invoke("update_live_params", { params }),
  toggleEngine: (): Promise<StatusSnapshot> => invoke("toggle_engine"),
  listAudioTargets: (): Promise<AudioTargetsDto> => invoke("list_audio_targets"),
  setAudioTarget: (target: AudioTargetDto): Promise<StatusSnapshot> =>
    invoke("set_audio_target", { target }),
  listProfiles: (): Promise<ProfilesSnapshotDto> => invoke("list_profiles"),
  saveProfile: (profile: ProfileDto): Promise<ProfilesSnapshotDto> =>
    invoke("save_profile", { profile }),
  deleteProfile: (name: string): Promise<ProfilesSnapshotDto> =>
    invoke("delete_profile", { name }),
  setProfileMode: (
    mode: ProfileModeDto,
    selectedProfile: string | null,
  ): Promise<ProfilesSnapshotDto> =>
    invoke("set_profile_mode", { mode, selectedProfile }),
  onStatusChanged: (handler: (status: StatusSnapshot) => void): Promise<UnlistenFn> =>
    listen<StatusSnapshot>("status_changed", (event) => handler(event.payload)),
};

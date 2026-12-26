use std::sync::Arc;

use tauri::State;

use crate::controller::DesktopController;
use crate::state::{
    AudioTargetDto, AudioTargetsDto, LiveParamsDto, ProfileDto, ProfileModeDto,
    ProfilesSnapshotDto, StatusSnapshot,
};

type SharedController = Arc<DesktopController>;

#[tauri::command]
pub fn get_status(controller: State<'_, SharedController>) -> StatusSnapshot {
    controller.status()
}

#[tauri::command]
pub fn test_waveform(
    waveform_id: u8,
    controller: State<'_, SharedController>,
) -> Result<(), String> {
    controller.test_waveform(waveform_id)
}

#[tauri::command]
pub fn update_live_params(
    params: LiveParamsDto,
    controller: State<'_, SharedController>,
) -> Result<StatusSnapshot, String> {
    controller.update_live_params(params)
}

#[tauri::command]
pub fn toggle_engine(controller: State<'_, SharedController>) -> Result<StatusSnapshot, String> {
    controller.toggle_engine()
}

#[tauri::command]
pub fn list_audio_targets(controller: State<'_, SharedController>) -> AudioTargetsDto {
    controller.list_audio_targets()
}

#[tauri::command]
pub fn set_audio_target(
    target: AudioTargetDto,
    controller: State<'_, SharedController>,
) -> Result<StatusSnapshot, String> {
    controller.set_audio_target(target)
}

#[tauri::command]
pub fn list_profiles(controller: State<'_, SharedController>) -> ProfilesSnapshotDto {
    controller.list_profiles()
}

#[tauri::command]
pub fn save_profile(
    profile: ProfileDto,
    controller: State<'_, SharedController>,
) -> Result<ProfilesSnapshotDto, String> {
    controller.save_profile(profile)
}

#[tauri::command]
pub fn delete_profile(
    name: String,
    controller: State<'_, SharedController>,
) -> Result<ProfilesSnapshotDto, String> {
    controller.delete_profile(name)
}

#[tauri::command]
pub fn set_profile_mode(
    mode: ProfileModeDto,
    selected_profile: Option<String>,
    controller: State<'_, SharedController>,
) -> Result<ProfilesSnapshotDto, String> {
    controller.set_profile_mode(mode, selected_profile)
}

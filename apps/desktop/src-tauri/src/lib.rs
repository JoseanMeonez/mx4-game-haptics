//! Tauri v2 tray-first desktop shell for Logitech MX Master 4 audio-to-haptics.

pub mod commands;
pub mod controller;
pub mod live_backend;
pub mod state;
pub mod tray;
pub mod worker;

use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use haptics_hal::profiles::{
    PlatformActiveAppDetector, TomlProfileStore, DEFAULT_POLL_INTERVAL_MS,
};
use tauri::{Emitter, Manager, RunEvent};

use crate::controller::DesktopController;
use crate::live_backend::{list_platform_processes, LiveEngineBackend};
use crate::tray::{refresh_tray, setup_tray, CONTROLS_WINDOW_LABEL};

const STATUS_EVENT: &str = "status_changed";

/// Starts the Tauri v2 desktop application with zero WebView window at launch.
pub fn run() {
    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::test_waveform,
            commands::update_live_params,
            commands::toggle_engine,
            commands::list_audio_targets,
            commands::set_audio_target,
            commands::list_profiles,
            commands::save_profile,
            commands::delete_profile,
            commands::set_profile_mode,
        ])
        .setup(|app| {
            let controller = init_controller(app.handle().clone())?;
            app.manage(Arc::clone(&controller));
            setup_tray(app.handle(), controller)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to build MX4 Game Haptics desktop app");

    app.run(handle_run_event);
}

fn handle_run_event(app_handle: &tauri::AppHandle, event: RunEvent) {
    match event {
        RunEvent::ExitRequested { api, code, .. } => {
            if code.is_none() {
                api.prevent_exit();
            } else {
                shutdown_controller(app_handle);
            }
        }
        RunEvent::Exit => shutdown_controller(app_handle),
        _ => {}
    }
}

fn shutdown_controller(app_handle: &tauri::AppHandle) {
    if let Some(ctrl) = app_handle.try_state::<Arc<DesktopController>>() {
        ctrl.shutdown();
    }
}

fn init_controller(app_handle: tauri::AppHandle) -> Result<Arc<DesktopController>, String> {
    let store = TomlProfileStore::with_default_path().map_err(|err| err.to_string())?;
    let slot: Arc<OnceLock<Weak<DesktopController>>> = Arc::new(OnceLock::new());
    let slot_cb = Arc::clone(&slot);
    let handle_cb = app_handle.clone();
    let on_status = Arc::new(move || {
        let Some(ctrl) = slot_cb.get().and_then(|weak| weak.upgrade()) else {
            return;
        };
        let snapshot = ctrl.status();
        if handle_cb
            .get_webview_window(CONTROLS_WINDOW_LABEL)
            .is_some()
        {
            let _ = handle_cb.emit(STATUS_EVENT, &snapshot);
        }
        let handle_ui = handle_cb.clone();
        let ctrl_ui = Arc::clone(&ctrl);
        let _ = handle_cb.run_on_main_thread(move || {
            refresh_tray(&handle_ui, &ctrl_ui);
        });
    });
    let controller = Arc::new(
        DesktopController::new(
            Box::new(store),
            Box::new(LiveEngineBackend::new()),
            PlatformActiveAppDetector::default(),
            Duration::from_millis(DEFAULT_POLL_INTERVAL_MS),
            on_status,
        )
        .map_err(|err| err.to_string())?,
    );
    controller.set_process_lister(Box::new(list_platform_processes));
    let _ = slot.set(Arc::downgrade(&controller));
    Ok(controller)
}

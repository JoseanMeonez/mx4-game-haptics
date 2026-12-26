use std::sync::Arc;

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::controller::DesktopController;
use crate::state::{ProfileModeDto, ProfilesSnapshotDto, StatusSnapshot};

pub const TRAY_ID: &str = "mx4-tray";
pub const CONTROLS_WINDOW_LABEL: &str = "controls";
const MENU_TOGGLE: &str = "toggle-engine";
const MENU_OPEN: &str = "open-controls";
const MENU_QUIT: &str = "quit-app";
const MENU_MODE_AUTO: &str = "mode-auto";
const MENU_PROFILE_PREFIX: &str = "profile:";

pub fn setup_tray(app: &AppHandle, controller: Arc<DesktopController>) -> tauri::Result<()> {
    let menu = build_tray_menu(app, &controller.status(), &controller.list_profiles())?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("MX4 Game Haptics")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = open_or_focus_controls(tray.app_handle());
            }
        })
        .on_menu_event(move |handle, event| {
            handle_menu_event(handle, event.id().as_ref(), &controller);
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let _ = builder.build(app)?;
    Ok(())
}

pub fn refresh_tray(app: &AppHandle, controller: &DesktopController) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    if let Ok(menu) = build_tray_menu(app, &controller.status(), &controller.list_profiles()) {
        let _ = tray.set_menu(Some(menu));
    }
}

pub fn open_or_focus_controls(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(CONTROLS_WINDOW_LABEL) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    let _window = WebviewWindowBuilder::new(
        app,
        CONTROLS_WINDOW_LABEL,
        WebviewUrl::App("index.html".into()),
    )
    .title("MX4 Game Haptics")
    .inner_size(960.0, 680.0)
    .min_inner_size(780.0, 560.0)
    .build()?;
    Ok(())
}

fn build_tray_menu(
    app: &AppHandle,
    status: &StatusSnapshot,
    profiles: &ProfilesSnapshotDto,
) -> tauri::Result<Menu<tauri::Wry>> {
    let status_text = format_status_label(status);
    let status_item = MenuItem::with_id(app, "status", status_text, false, None::<&str>)?;
    let toggle_label = if status.live_params.enabled {
        "Pause Engine"
    } else {
        "Enable Engine"
    };
    let toggle_item = MenuItem::with_id(app, MENU_TOGGLE, toggle_label, true, None::<&str>)?;
    let profiles_submenu = build_profiles_submenu(app, profiles)?;
    let open_item = MenuItem::with_id(app, MENU_OPEN, "Open Controls", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT, "Quit", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    Menu::with_items(
        app,
        &[
            &status_item,
            &sep1,
            &toggle_item,
            &profiles_submenu,
            &open_item,
            &sep2,
            &quit_item,
        ],
    )
}

fn build_profiles_submenu(
    app: &AppHandle,
    profiles: &ProfilesSnapshotDto,
) -> tauri::Result<Submenu<tauri::Wry>> {
    let submenu = Submenu::with_id(app, "profiles-menu", "Profiles", true)?;
    let is_auto = profiles.active_mode == ProfileModeDto::Auto;
    let auto_item =
        CheckMenuItem::with_id(app, MENU_MODE_AUTO, "Auto", true, is_auto, None::<&str>)?;
    submenu.append(&auto_item)?;
    let sep = PredefinedMenuItem::separator(app)?;
    submenu.append(&sep)?;
    for profile in &profiles.profiles {
        let checked = !is_auto && profile.name == profiles.selected_profile;
        let id = format!("{MENU_PROFILE_PREFIX}{}", profile.name);
        let item = CheckMenuItem::with_id(app, id, &profile.name, true, checked, None::<&str>)?;
        submenu.append(&item)?;
    }
    Ok(submenu)
}

fn handle_menu_event(app: &AppHandle, id: &str, controller: &DesktopController) {
    match id {
        MENU_TOGGLE => {
            let _ = controller.toggle_engine();
        }
        MENU_OPEN => {
            let _ = open_or_focus_controls(app);
        }
        MENU_QUIT => {
            controller.shutdown();
            app.exit(0);
        }
        MENU_MODE_AUTO => {
            let _ = controller.set_profile_mode(ProfileModeDto::Auto, None);
        }
        other => {
            if let Some(name) = other.strip_prefix(MENU_PROFILE_PREFIX) {
                let _ = controller.set_profile_mode(ProfileModeDto::Manual, Some(name.to_owned()));
            }
        }
    }
}

fn format_status_label(status: &StatusSnapshot) -> String {
    if !status.connected {
        return "Disconnected".to_owned();
    }
    match status.transport.as_deref() {
        Some("Logi Bolt") => "Connected — Logi Bolt".to_owned(),
        Some("Bluetooth LE") => "Connected — BLE".to_owned(),
        Some(other) => format!("Connected — {other}"),
        None => "Connected".to_owned(),
    }
}

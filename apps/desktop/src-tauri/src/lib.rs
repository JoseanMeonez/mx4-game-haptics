//! Tauri v2 tray-first desktop shell for Logitech MX Master 4 audio-to-haptics.

/// Starts the Tauri v2 desktop application.
pub fn run() {
    let app = tauri::Builder::default()
        .build(tauri::generate_context!())
        .expect("failed to build MX4 Game Haptics desktop app");
    app.run(|_app_handle, _event| {});
}

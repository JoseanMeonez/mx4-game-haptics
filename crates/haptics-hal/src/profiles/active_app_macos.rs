use haptics_core::ports::ActiveAppDetector;
use objc2_app_kit::NSWorkspace;

use crate::profiles::proc_name::executable_from_path_str;

/// macOS frontmost application detector backed by `NSWorkspace::sharedWorkspace()`.
#[derive(Debug, Default, Clone, Copy)]
pub struct MacOsActiveAppDetector;

impl ActiveAppDetector for MacOsActiveAppDetector {
    fn foreground_executable(&self) -> Option<String> {
        objc2::rc::autoreleasepool(|_| {
            let workspace = NSWorkspace::sharedWorkspace();
            let app = workspace.frontmostApplication()?;
            let name = app
                .executableURL()
                .and_then(|url| url.lastPathComponent())
                .and_then(|component| executable_from_path_str(&component.to_string()));
            if let Some(name) = name {
                return Some(name);
            }
            let localized = app.localizedName()?;
            executable_from_path_str(&localized.to_string())
        })
    }
}

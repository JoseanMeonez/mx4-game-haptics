use haptics_core::profiles::normalize_executable_name;

/// Extracts a normalized non-empty executable basename from a full path string.
#[must_use]
pub fn executable_from_path_str(raw: &str) -> Option<String> {
    let name = normalize_executable_name(raw);
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// Normalizes a Linux `/proc/<pid>/comm` value by stripping trailing NULs and newlines.
#[must_use]
pub fn executable_from_proc_comm(raw: &str) -> Option<String> {
    let trimmed = raw.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    executable_from_path_str(trimmed)
}

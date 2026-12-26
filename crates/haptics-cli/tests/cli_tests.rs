use std::process::Command;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_haptics-cli"))
}

#[test]
fn no_args_prints_usage_and_exits_success() {
    let output = cli().output().expect("run haptics-cli");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Usage:"), "stdout was: {stdout}");
}

#[test]
fn bench_prints_block_count_and_exits_success() {
    let output = cli()
        .args(["bench", "--blocks", "200"])
        .output()
        .expect("run haptics-cli bench");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Bench: 200 blocks,"),
        "stdout was: {stdout}"
    );
}

#[test]
fn bench_emits_pulses_across_multiple_bursts() {
    let output = cli()
        .args(["bench", "--blocks", "200"])
        .output()
        .expect("run haptics-cli bench");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Bench: 200 blocks, 10 pulses,"),
        "stdout was: {stdout}"
    );
}

#[test]
fn unknown_command_prints_error_to_stderr_and_exits_nonzero() {
    let output = cli()
        .arg("frobnicate")
        .output()
        .expect("run haptics-cli unknown");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unknown command"), "stderr was: {stderr}");
}

#[test]
fn profiles_command_prints_default_and_path() {
    let path = std::env::temp_dir().join(format!("mx4-cli-profiles-{}.toml", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let output = cli()
        .args(["profiles", "--path", path.to_str().expect("utf8 path")])
        .output()
        .expect("run haptics-cli profiles");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Mode:"), "stdout was: {stdout}");
    assert!(stdout.contains("[default]"), "stdout was: {stdout}");
}

#[test]
fn active_app_command_exits_success() {
    let output = cli()
        .arg("active-app")
        .output()
        .expect("run haptics-cli active-app");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Foreground:"), "stdout was: {stdout}");
}

#[test]
fn usage_lists_phase3_commands() {
    let output = cli().output().expect("run haptics-cli");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("profiles"), "stdout was: {stdout}");
    assert!(stdout.contains("active-app"), "stdout was: {stdout}");
    assert!(stdout.contains("--auto-profile"), "stdout was: {stdout}");
}

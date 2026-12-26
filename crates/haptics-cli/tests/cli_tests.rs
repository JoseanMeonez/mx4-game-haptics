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

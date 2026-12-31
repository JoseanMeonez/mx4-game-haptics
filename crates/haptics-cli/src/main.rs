mod commands;
mod listen;

use std::path::PathBuf;
use std::process::ExitCode;

use commands::{run_active_app, run_bench, run_play, run_probe, run_profiles};
use haptics_core::config::CharacterParams;
use listen::{run_listen, ListenOptions};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = dispatch(&args);
    if let Err(err) = result {
        eprintln!("error: {err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn dispatch(args: &[String]) -> Result<(), String> {
    let Some(cmd) = args.first().map(String::as_str) else {
        print_usage();
        return Ok(());
    };
    match cmd {
        "probe" => run_probe().map_err(|e| e.to_string()),
        "play" => parse_and_play(&args[1..]),
        "bench" => parse_and_bench(&args[1..]),
        "listen" => parse_and_listen(&args[1..]),
        "profiles" => parse_and_profiles(&args[1..]),
        "active-app" => {
            run_active_app();
            Ok(())
        }
        _ => Err(format!("unknown command '{cmd}'")),
    }
}

fn parse_and_play(args: &[String]) -> Result<(), String> {
    let id_str = args.first().ok_or("missing <waveform_id>")?;
    let waveform_id = id_str.parse::<u8>().map_err(|_| "invalid waveform_id")?;
    let intensity = parse_flag(args, "--intensity")?;
    run_play(waveform_id, intensity).map_err(|e| e.to_string())
}

fn parse_and_bench(args: &[String]) -> Result<(), String> {
    let blocks = parse_flag(args, "--blocks")?.unwrap_or(1_000);
    run_bench(blocks).map_err(|e| e.to_string())
}

fn parse_and_profiles(args: &[String]) -> Result<(), String> {
    let path = flag_value(args, "--path").map(PathBuf::from);
    run_profiles(path).map_err(|e| e.to_string())
}

fn parse_and_listen(args: &[String]) -> Result<(), String> {
    let defaults = ListenOptions::default();
    let opts = ListenOptions {
        process: flag_value(args, "--process").map(str::to_owned),
        lowpass_hz: parse_flag(args, "--lowpass")?.unwrap_or(defaults.lowpass_hz),
        threshold: parse_flag(args, "--threshold")?.unwrap_or(defaults.threshold),
        cooldown_ms: parse_flag(args, "--cooldown")?.unwrap_or(defaults.cooldown_ms),
        intensity: parse_flag(args, "--intensity")?.unwrap_or(defaults.intensity),
        duration_secs: parse_flag(args, "--duration-secs")?,
        auto_profile: has_flag(args, "--auto-profile"),
        profiles_file: flag_value(args, "--profiles-file").map(PathBuf::from),
        character: parse_character(args)?,
    };
    run_listen(opts).map_err(|e| e.to_string())
}

fn parse_character(args: &[String]) -> Result<CharacterParams, String> {
    let defaults = CharacterParams::default();
    Ok(CharacterParams {
        enabled: !has_flag(args, "--no-character"),
        sharp_waveform_id: parse_flag(args, "--sharp-id")?.unwrap_or(defaults.sharp_waveform_id),
        damp_waveform_id: parse_flag(args, "--damp-id")?.unwrap_or(defaults.damp_waveform_id),
        sustained_waveform_id: parse_flag(args, "--sustained-id")?
            .unwrap_or(defaults.sustained_waveform_id),
        sharp_max_ratio: parse_flag(args, "--sharp-max")?.unwrap_or(defaults.sharp_max_ratio),
        sustain_min_ratio: parse_flag(args, "--sustain-min")?.unwrap_or(defaults.sustain_min_ratio),
        tail_sustain_ratio: parse_flag(args, "--tail-ratio")?
            .unwrap_or(defaults.tail_sustain_ratio),
        tail_hold_ms: parse_flag(args, "--tail-ms")?.unwrap_or(defaults.tail_hold_ms),
        sustain_lockout_ms: parse_flag(args, "--sustain-lockout")?
            .unwrap_or(defaults.sustain_lockout_ms),
    })
}

fn parse_flag<T: std::str::FromStr>(args: &[String], flag: &str) -> Result<Option<T>, String> {
    flag_value(args, flag)
        .map(|v| v.parse::<T>().map_err(|_| format!("invalid {flag}")))
        .transpose()
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].as_str())
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|arg| arg == flag)
}

fn print_usage() {
    println!("Usage:");
    println!("  haptics-cli probe");
    println!("  haptics-cli play <waveform_id> [--intensity <0..100>]");
    println!("  haptics-cli bench [--blocks <n>]");
    println!("  haptics-cli profiles [--path <file>]");
    println!("  haptics-cli active-app");
    println!(
        "  haptics-cli listen [--process <exe>] [--lowpass <hz>] [--threshold <f32>] [--cooldown <ms>] [--intensity <0..100>] [--duration-secs <n>] [--auto-profile] [--profiles-file <file>]"
    );
    println!(
        "     [--no-character] [--sharp-id <u8>] [--damp-id <u8>] [--sustained-id <u8>] [--sharp-max <0..1>] [--sustain-min <0..1>] [--tail-ratio <0..1>] [--tail-ms <ms>] [--sustain-lockout <ms>]"
    );
}

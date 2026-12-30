//! Build-only adapters for cc-rs and GNU dlltool when using the Rust GNU host.
use std::{
    env,
    process::{Command, ExitCode},
};

fn main() -> ExitCode {
    let exe = env::current_exe().expect("executable path");
    let mut zig = Command::new(env::var_os("BLINKVIEW_ZIG").expect("Zig location"));
    let args = env::args_os().skip(1);
    match exe.file_stem().and_then(|name| name.to_str()) {
        Some("as") => {
            zig.args([
                "cc",
                "-target",
                "x86_64-windows-gnu",
                "-c",
                "-x",
                "assembler",
            ]);
            zig.args(args.filter(|arg| arg != "--64"));
        }
        Some("zig-ar") => {
            zig.arg("ar").args(args);
        }
        Some("zig-cc") => {
            zig.args([
                "cc",
                "-target",
                "x86_64-windows-gnu",
                "-fno-sanitize=all",
                "-fno-stack-protector",
                "-g0",
            ]);
            zig.args(args.filter(|arg| arg != "--target=x86_64-pc-windows-gnu"));
        }
        _ => return ExitCode::FAILURE,
    }
    match zig.status() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("Zig: {err}");
            ExitCode::FAILURE
        }
    }
}

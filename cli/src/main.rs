//! Build and inspect standalone Birlinn projects.
mod android;
mod ios;
mod new;
mod project;
mod target;
mod tools;
mod ui;
mod web;

type Result<T, E = String> = std::result::Result<T, E>;

use std::{
    env,
    ffi::OsString,
    fs,
    process::{self, Command},
};

const HELP: &str = "Birlinn alpha
Usage: birlinn <command> [target] [options]

  new <path> [--template NAME]   Create a counter or reading-list app (new --list)
  doctor [target]                Check toolchains
  devices                        List hosts, connected phones and emulators
  build | run | dev <target>     Compile, launch or watch and rebuild
  tree | permissions <target>    Resolve dependencies or native capabilities
  logs android|ios               Follow app logs
  snap android|ios <png>         Capture the mobile screen
  inspect android <xml>          Read the active Android accessibility tree
  ui <action>                    Drive a test app and check properties (ui --help)
  inspect <json> | snap <png>    Inspect a headless Rune UI
  check [target] | test          Check a target or run locked Cargo tests

Targets: windows, linux, macos, desktop (local), web, android, ios
Options: --device ID | --emulator NAME, --physical (iOS), --abi ABI (Android)
         --features a,b, --production, --release, --compact, --port PORT (web)
         --renderer cpu|auto|gpu (desktop run and dev only)
         --hot (desktop dev, requires Rune CLI and dx)
Omit the target for locked Cargo commands. See https://github.com/jtwebman/birlinn/tree/main/cli";

fn main() {
    match dispatch(env::args_os().skip(1).collect()) {
        Ok(status) => process::exit(status),
        Err(message) => {
            eprintln!("birlinn: {message}");
            process::exit(1);
        }
    }
}

fn dispatch(args: Vec<OsString>) -> Result<i32, String> {
    let Some((command, rest)) = args.split_first() else {
        println!("{HELP}");
        return Ok(0);
    };
    let command = command.to_str().ok_or("expected a command")?;
    match command {
        "help" | "-h" | "--help" => println!("{HELP}"),
        "-V" | "--version" => println!("birlinn {} (alpha)", env!("CARGO_PKG_VERSION")),
        "doctor" if rest.is_empty() => doctor()?,
        "new" => new::dispatch(rest)?,
        "ui" => return ui::dispatch(rest),
        "doctor" if rest.len() == 1 => tools::doctor(&rest[0].to_string_lossy())?,
        "devices" if rest.is_empty() => tools::devices()?,
        "dev" if rest.is_empty() => target::dispatch("dev", "desktop", &[])?,
        "run" | "build" | "dev" | "check" | "inspect" | "snap" | "tree" | "permissions"
        | "logs"
            if matches!(command, "dev" | "logs" | "permissions")
                || rest.first().is_some_and(|arg| {
                    matches!(
                        arg.to_str(),
                        Some("android" | "ios" | "web" | "desktop" | "windows" | "linux" | "macos")
                    )
                }) =>
        {
            let args = rest
                .iter()
                .map(|s| {
                    s.to_str()
                        .map(str::to_owned)
                        .ok_or("invalid target argument")
                })
                .collect::<Result<Vec<_>, _>>()?;
            let (platform, flags) = args
                .split_first()
                .ok_or("expected a target. Try birlinn --help")?;
            target::dispatch(command, platform, flags)?;
        }
        "run" | "build" if rest.is_empty() && std::path::Path::new("birlinn.toml").exists() => {
            target::dispatch(command, "desktop", &[])?
        }
        "inspect" | "snap" => {
            let mut settings = project::Options::default();
            settings.features.push("tooling".into());
            let (flag, suffix) = if command == "snap" {
                ("--snap", ".png")
            } else {
                ("--tree", ".json")
            };
            let Some((output, options)) = rest
                .split_first()
                .filter(|(path, _)| path.to_string_lossy().ends_with(suffix))
            else {
                return Err(format!("usage: birlinn {command} <file{suffix}> [options]"));
            };
            let mut forwards = Vec::new();
            let mut iter = options.iter();
            while let Some(value) = iter.next() {
                if value == "--features" || value == "-F" {
                    let names = iter
                        .next()
                        .and_then(|s| s.to_str())
                        .ok_or("--features needs a list")?;
                    settings
                        .features
                        .extend(names.split(',').map(str::to_owned));
                } else if value == "--production" {
                    settings.production = true;
                } else {
                    forwards.push(value);
                }
            }
            let mut cargo = if std::path::Path::new("birlinn.toml").exists() {
                project::Project::load(env::consts::OS, settings)?.cargo("run", None)
            } else {
                let mut c = Command::new("cargo");
                c.args([
                    "run",
                    "--locked",
                    "--features",
                    &settings.features.join(","),
                ]);
                c
            };
            return run(cargo
                .args(["--", "--settle"])
                .arg(flag)
                .arg(output)
                .args(forwards));
        }
        "run" | "build" | "check" | "test" | "tree" => {
            let mut cargo = Command::new("cargo");
            cargo.arg(command);
            if !rest
                .iter()
                .take_while(|arg| *arg != "--")
                .any(|arg| arg == "--locked")
            {
                cargo.arg("--locked");
            }
            return run(cargo.args(rest));
        }
        _ => return Err(format!("unknown command '{command}'. Try birlinn --help.")),
    }
    Ok(0)
}

// Inherit the terminal, including Cargo's diagnostics, and preserve its exit code.
fn run(cmd: &mut Command) -> Result<i32, String> {
    cmd.status()
        .map(|status| status.code().unwrap_or(1))
        .map_err(|e| {
            format!(
                "could not start {} ({e}). Install Rust from https://rustup.rs/.",
                cmd.get_program().to_string_lossy()
            )
        })
}

fn doctor() -> Result<(), String> {
    for tool in ["cargo", "rustc"] {
        if run(Command::new(tool).arg("--version"))? != 0 {
            return Err(format!(
                "check the active {tool} installation with rustup show"
            ));
        }
    }
    // Link a tiny program without fetching dependencies or running project code.
    let dir = env::temp_dir().join(format!("birlinn-doctor-{}", process::id()));
    fs::create_dir(&dir).map_err(|e| format!("could not create {} ({e})", dir.display()))?;
    let status = fs::write(dir.join("probe.rs"), "fn main() {}")
        .map_err(|e| e.to_string())
        .and_then(|_| {
            run(Command::new("rustc")
                .current_dir(&dir)
                .args(["--edition=2024", "probe.rs"]))
        });
    fs::remove_dir_all(&dir).map_err(|e| format!("clean up {} ({e})", dir.display()))?;
    if status? != 0 {
        return Err(
            "could not link a desktop app. Check https://birlinn.dev/docs/platforms/".into(),
        );
    }
    println!(
        "Desktop linker OK ({} {})",
        env::consts::OS,
        env::consts::ARCH
    );
    Ok(())
}

fn checked(cmd: &mut Command) -> Result<()> {
    let status = cmd
        .status()
        .map_err(|e| format!("start {} ({e})", cmd.get_program().to_string_lossy()))?;
    if !status.success() {
        return Err(format!(
            "{} failed ({status})",
            cmd.get_program().to_string_lossy()
        ));
    }
    Ok(())
}
fn output(cmd: &mut Command) -> Result<String> {
    let out = cmd
        .output()
        .map_err(|e| format!("start {} ({e})", cmd.get_program().to_string_lossy()))?;
    if !out.status.success() {
        return Err(format!(
            "{} failed. {} {}",
            cmd.get_program().to_string_lossy(),
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn notices(m: &project::Metadata, dest: &std::path::Path) -> Result<()> {
    let rune = m.directory("rune")?;
    let copy = || -> std::io::Result<()> {
        fs::create_dir_all(dest)?;
        fs::write(
            dest.join("Birlinn-LICENSE.txt"),
            include_bytes!("../../LICENSE"),
        )?;
        for e in fs::read_dir(rune.join("../.."))? {
            let e = e?;
            if e.file_type()?.is_file() && e.file_name().to_string_lossy().starts_with("LICENSE") {
                fs::copy(
                    e.path(),
                    dest.join(format!("Rune-{}", e.file_name().to_string_lossy())),
                )?;
            }
        }
        for license in ["IBMPlexMono-LICENSE.txt", "Inter-LICENSE.txt"] {
            fs::copy(rune.join("assets").join(license), dest.join(license))?;
        }
        Ok(())
    };
    copy().map_err(|e| format!("copy licenses ({e})"))
}

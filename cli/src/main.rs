//! Desktop developer tools. Only the Rust standard library is needed to install.
mod new;

use std::{
    env,
    ffi::OsString,
    fs,
    process::{self, Command},
};

const HELP: &str = "Birlinn · v0.1 alpha

Usage: birlinn <command> [options]

  doctor               Check Cargo, Rust and the host linker
  new <path>           Create a standalone desktop app in a new directory
  run [-- <args>]      Launch the app on this computer
  check                Type-check the project
  build [--release]    Compile the app
  test                 Run the project's tests
  tree                 Show the Cargo dependency tree
  inspect <json>       Save the Rune UI tree without opening a window
  snap <png> [options] Render a PNG without opening a window

run, check, build, test and tree take Cargo options and use --locked.
inspect and snap accept Rune options such as --size 390x844 --scale 1.
https://birlinn.dev/docs/cli/";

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
        "new" if rest.len() == 1 && rest[0] != "--help" => new::create(rest[0].as_ref())?,
        "new" => return Err("usage: birlinn new <path>".into()),
        "doctor" => return Err("usage: birlinn doctor".into()),
        "inspect" | "snap" => {
            let mut cargo = Command::new("cargo");
            cargo.args(["run", "--locked", "--features", "tooling", "--", "--settle"]);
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
            return run(cargo.arg(flag).arg(output).args(options));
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

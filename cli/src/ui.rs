//! The UI tools travel with the CLI. No test library is linked into the app.
use crate::{Result, project, tools};
use serde_json::json;
use std::{
    env,
    ffi::OsString,
    io::{self, Read, Write},
    path::Path,
    process::{Command, Stdio},
};

const HELP: &str = "Usage: birlinn ui <action> [options]

  observe                     Describe visible controls as JSON
  tap NAME [--role ROLE]      Touch a named control
  type TEXT | backspace       Edit the focused field
  swipe [up|down] | back      Scroll the list or go back
  act JSON                    Send one action. Use - for standard input
  explore [--steps 10]        Generate a journey and minimize failed properties
  replay TRACE                Replay recorded actions on a fresh launch
  shrink TRACE                Reduce a recorded property failure

  --device ID                 Android device, optional with one connected
  --activity PACKAGE/CLASS   Override the development activity from birlinn.toml
  --spec FILE                 Python choices/check module, defaults to tests/ui.py for journeys
                              Or use reading-list or reading-scroll for the 10,000-book app
  --seed N --output PATH      Seed and fresh trace file
  --no-shrink --max-runs N    Skip or bound automatic minimization (default 24 trials)
  --state PATH                Cache interactive observations and return changes
  --platform android          Android is the default
  --platform windows|linux    Desktop target with --exe PATH or --pid ID
  --platform macos|ios        Experimental Appium --session ID --bundle ID [--appium-port 4723]

Requires Python 3.10+. Run journeys only against disposable test data.";

// Send the sources over a pipe to avoid command-line length limits and shared temp files.
const BOOT: &str = r#"import json, sys, types, io
payload = json.load(sys.stdin)
sys.stdin = io.StringIO(payload['input'])
for name, source in payload['modules']:
    module = sys.modules[name] = types.ModuleType(name)
    exec(compile(source, '<' + name + '>', 'exec'), module.__dict__)
sys.modules['ui_desktop'].WINDOWS_SCRIPT = payload['windows']
module.run(payload['defaults'])
"#;

pub fn dispatch(rest: &[OsString]) -> Result<i32> {
    match run(rest) {
        Ok(code) => Ok(code),
        Err(message) => {
            println!("{}", json!({"status": "failed", "error": message}));
            Ok(1)
        }
    }
}

fn run(rest: &[OsString]) -> Result<i32> {
    if rest.is_empty() || rest.iter().any(|a| a == "-h" || a == "--help") {
        println!("{HELP}");
        return Ok(0);
    }
    let option = |key: &str| {
        rest.iter().enumerate().find_map(|(i, arg)| {
            let arg = arg.to_str()?;
            if arg == key {
                rest.get(i + 1)?.to_str()
            } else {
                arg.strip_prefix(key)?.strip_prefix('=')
            }
        })
    };
    let mut activity = None;
    let mut adb = None;
    let mut device = None;
    if option("--platform").unwrap_or("android") == "android" {
        if option("--activity").is_none() && Path::new("birlinn.toml").exists() {
            let p = project::Project::load("android", Default::default())?;
            activity = Some(format!("{}/dev.birlinn.host.BirlinnActivity", p.id));
        }
        adb = tools::adb().ok().map(|c| c.get_program().to_os_string());
        if option("--device").is_none() {
            device = Some(tools::android_device(&Default::default())?);
        }
    }
    let mut input = String::new();
    if rest.iter().any(|a| a == "act") && rest.iter().any(|a| a == "-") {
        io::stdin()
            .read_to_string(&mut input)
            .map_err(|e| e.to_string())?;
    }
    let payload = json!({
        "modules": [
            ["birlinn_ui", include_str!("../../testing/birlinn_ui.py")],
            ["reading_list", include_str!("../../testing/reading_list.py")],
            ["reading_scroll", include_str!("../../testing/reading_scroll.py")],
            ["ui_tools", include_str!("../../testing/ui_tools.py")],
            ["ui_desktop", include_str!("../../testing/ui_desktop.py")],
            ["ui_apple", include_str!("../../testing/ui_apple.py")],
            ["ui_cli", include_str!("../../testing/ui_cli.py")]
        ],
        "windows": include_str!("../../testing/ui_windows.ps1"),
        "defaults": {"activity":activity, "device":device,
                     "adb":adb.as_ref().map(|s| s.to_string_lossy())},
        "input": input
    });
    let python = env::var_os("BIRLINN_PYTHON")
        .unwrap_or_else(|| if cfg!(windows) { "python" } else { "python3" }.into());
    let mut child = Command::new(python)
        .args(["-I", "-B", "-X", "utf8", "-c", BOOT])
        .args(rest)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("start Python 3.10+ ({e}). Set BIRLINN_PYTHON to its executable"))?;
    let write = child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.to_string().as_bytes());
    let status = child.wait().map_err(|e| e.to_string())?;
    write.map_err(|e| format!("sending the UI runner failed ({e})"))?;
    Ok(status.code().unwrap_or(1))
}

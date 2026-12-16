//! Exercise the actual watcher, Cargo and a short-lived console app, without a GPU.
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn wait_for(test: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(45);
    while !test() {
        assert!(
            Instant::now() < deadline,
            "watcher did not reach expected state"
        );
        thread::sleep(Duration::from_millis(100));
    }
}

fn source(dir: &Path, marker: &str) {
    fs::write(
        dir.join("src/main.rs"),
        format!(
            r#"
fn main() {{
    assert_eq!(std::env::var("RUST_BACKTRACE").unwrap(), "1");
    for i in 0..1200 {{
        if std::path::Path::new("stop").exists() {{
            std::fs::write("stopped", "").unwrap();
            return;
        }}
        std::fs::write("{marker}", format!("{{}} {{i}}", std::process::id())).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
    }}
}}
"#
        ),
    )
    .unwrap();
}

#[test]
fn failed_rebuild_keeps_running_app_until_next_save() {
    let dir = std::env::temp_dir().join(format!("birlinn-watch-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::create_dir(dir.join("src")).unwrap();
    source(&dir, "before");
    fs::write(
        dir.join("Cargo.toml"),
        "[workspace]\n[package]\nname='preview'\nversion='0.1.0'\nedition='2024'\n",
    )
    .unwrap();
    fs::write(
        dir.join("birlinn.toml"),
        "[app]\nname='Preview'\nid='dev.example.preview'\nicon='icon.png'\n",
    )
    .unwrap();
    assert!(
        Command::new("cargo")
            .args(["generate-lockfile", "--offline"])
            .current_dir(&dir)
            .status()
            .unwrap()
            .success()
    );
    let mut watcher = Command::new(env!("CARGO_BIN_EXE_birlinn"))
        .arg("dev")
        .current_dir(&dir)
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .env("CARGO_NET_OFFLINE", "true")
        .env_remove("RUST_BACKTRACE")
        .stderr(Stdio::from(fs::File::create(dir.join("errors")).unwrap()))
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let result = std::panic::catch_unwind(|| {
        let read = |path: &str| fs::read_to_string(dir.join(path)).unwrap_or_default();
        wait_for(|| read("before").contains(' '));
        fs::write(
            dir.join("src/main.rs"),
            "compile_error!(\"test rebuild failure\"); fn main() {}",
        )
        .unwrap();
        wait_for(|| read("errors").contains("save to retry"));
        let previous = read("before");
        wait_for(|| read("before").contains(' ') && read("before") != previous);
        source(&dir, "after");
        wait_for(|| read("after").contains(' '));
    });
    fs::write(dir.join("stop"), "").unwrap();
    let _ = watcher.kill();
    watcher.wait().unwrap();
    if let Err(err) = result {
        eprintln!(
            "{}",
            fs::read_to_string(dir.join("errors")).unwrap_or_default()
        );
        std::panic::resume_unwind(err)
    }
    wait_for(|| dir.join("stopped").exists());
    // On Windows the process must release its executable before removing the fixture.
    wait_for(|| fs::remove_dir_all(&dir).is_ok() || !dir.exists());
}

use std::{fs, process::Command};

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_birlinn"))
}

#[test]
fn new_renames_the_whole_app_and_preserves_existing_files() {
    let folder = std::env::temp_dir().join(format!("birlinn cli test {}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    let app = folder.join("sea-glass");
    let result = cli().arg("new").arg(&app).output().unwrap();
    assert!(result.status.success(), "{result:?}");
    for file in ["Cargo.toml", "Cargo.lock", "src/main.rs", "README.md"] {
        let source = fs::read_to_string(app.join(file)).unwrap();
        assert!(source.contains("sea-glass"));
        assert!(!source.contains("first-birlinn"));
    }
    for path in [
        "build.rs",
        "assets/icon.png",
        "i18n/add.en.txt",
        "platforms/web/index.html",
        "src/lib.rs",
        "src/app/mod.rs",
        "src/ui/mod.rs",
        "src/services/mod.rs",
        "src/domain/mod.rs",
        "tests/app.rs",
        "tests/ui.py",
    ] {
        assert!(app.join(path).is_file(), "missing {path}");
    }
    let cfg = fs::read_to_string(app.join("birlinn.toml")).unwrap();
    assert!(cfg.contains("dev.birlinn.seaxhglass.dev"));
    assert!(app.join(".gitignore").is_file() && app.join("LICENSE").is_file());
    fs::write(app.join("Cargo.toml"), "my edits").unwrap();
    assert!(
        !cli()
            .arg("new")
            .arg(&app)
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(
        fs::read_to_string(app.join("Cargo.toml")).unwrap(),
        "my edits"
    );
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn malformed_requests_fail_without_creating_a_project() {
    let folder = std::env::temp_dir().join(format!("birlinn-invalid-{}", std::process::id()));
    for name in [
        "123",
        "with space",
        "bad.name",
        "COM1",
        "aux",
        "birlinn",
        "test",
    ] {
        assert!(
            !cli()
                .arg("new")
                .arg(folder.join(name))
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    assert!(!folder.exists());
    for args in [&["new"][..], &["snap"], &["snap", "file.txt"], &["typo"]] {
        assert!(!cli().args(args).output().unwrap().status.success());
    }
}

#[test]
fn cargo_failures_reach_the_caller() {
    let output = cli()
        .args(["check", "--manifest-path", "does-not-exist/Cargo.toml"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("does-not-exist"));
}

#[test]
fn permission_reports_follow_the_resolved_target_and_profile_without_an_sdk() {
    let folder = std::env::temp_dir().join(format!("birlinn-profiles-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    fs::create_dir(folder.join("src")).unwrap();
    fs::write(folder.join("src/lib.rs"), "").unwrap();
    // Use a local fixture to exercise real Cargo feature resolution, including aliases.
    fs::write(
        folder.join("Cargo.toml"),
        r#"
        [workspace]
        [package]
        name="birlinn-native"
        version="0.1.0"
        edition="2024"
        [features]
        camera=[]
        location=[]
        sensors=["location"]
        photos=[]
    "#,
    )
    .unwrap();
    let cfg = r#"
        [app]
        name="Reports"
        id="dev.example.reports"
        icon="icon.png"
        [development]
        features=["camera"]
        [production]
        features=["sensors"]
        [android]
        features=["photos"]
        internet=true
    "#;
    let config = folder.join("birlinn.toml");
    fs::write(&config, cfg).unwrap();
    assert!(
        Command::new("cargo")
            .current_dir(&folder)
            .args(["generate-lockfile", "--offline"])
            .status()
            .unwrap()
            .success()
    );
    let report = |args: &[&str]| {
        let output = cli()
            .current_dir(&folder)
            .env("CARGO_NET_OFFLINE", "true")
            .arg("permissions")
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let dev = report(&["android"]);
    assert!(dev.contains("dev.example.reports.dev") && dev.contains("android.permission.CAMERA"));
    assert!(!dev.contains("ACCESS_COARSE_LOCATION"));
    let prod = report(&["android", "--production"]);
    assert!(
        prod.contains("ACCESS_COARSE_LOCATION") && prod.contains("android.permission.INTERNET")
    );
    assert!(!prod.contains("android.permission.CAMERA") && !prod.contains("reports.dev"));
    assert!(!report(&["web"]).contains("photos"));
    fs::write(
        config,
        cfg.replace("[production]", "[production]\nid='dev.example.reports.dev'"),
    )
    .unwrap();
    assert!(
        !cli()
            .current_dir(&folder)
            .args(["permissions", "android"])
            .output()
            .unwrap()
            .status
            .success()
    );
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn templates_are_discoverable_and_invalid_choices_write_nothing() {
    let dir = std::env::temp_dir().join(format!("birlinn-template-{}", std::process::id()));
    for flag in ["--list", "--help"] {
        let list = cli().args(["new", flag]).output().unwrap();
        assert!(list.status.success());
        let help = String::from_utf8(list.stdout).unwrap();
        assert!(help.contains("counter") && help.contains("reading-list"));
    }
    let bad = cli()
        .arg("new")
        .arg(&dir)
        .args(["--template", "unknown"])
        .output()
        .unwrap();
    assert!(!bad.status.success() && !dir.exists());
    assert!(String::from_utf8_lossy(&bad.stderr).contains("new --list"));
    let result = cli()
        .args(["new", "--template", "reading-list"])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let manifest = fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    let manifest = manifest.parse::<toml_edit::DocumentMut>().unwrap();
    assert!(manifest["features"].get("sample-library").is_some());
    assert!(
        manifest["dependencies"]["rune"]["features"]
            .as_array()
            .unwrap()
            .iter()
            .any(|feature| feature.as_str() == Some("virtual-list"))
    );
    let spec = fs::read_to_string(dir.join("tests/ui.py")).unwrap();
    assert!(spec.contains("SAMPLE_LIBRARY = False"));
    let desktop = &manifest["target"][r#"cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))"#]
        ["dependencies"];
    assert!(
        desktop["rune"]["features"]
            .as_array()
            .unwrap()
            .iter()
            .any(|feature| feature.as_str() == Some("cpu-boot"))
    );
    assert!(
        fs::read_to_string(dir.join("src/ui/mod.rs"))
            .unwrap()
            .contains("virtual_rows")
    );
    let entry = fs::read_to_string(dir.join("src/lib.rs")).unwrap();
    assert!(entry.contains("app.cpu_first(rune::CpuFirst::Only)"));
    assert!(!dir.join("i18n/add.en.txt").exists());
    assert!(dir.join("src/services/mod.rs").is_file());
    assert!(!dir.join("src/services/native.rs").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn check_uses_the_selected_environment_and_configured_features() {
    let dir = std::env::temp_dir().join(format!("birlinn-check-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::create_dir(dir.join("src")).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        r#"[workspace]
[package]
name="check-config"
version="0.1.0"
edition="2024"
[features]
enabled=[]
"#,
    )
    .unwrap();
    fs::write(
        dir.join("birlinn.toml"),
        r#"[app]
name="Fixture"
id="dev.birlinn.fixture"
icon="icon.png"
[production]
features=["enabled"]
"#,
    )
    .unwrap();
    fs::write(
        dir.join("src/lib.rs"),
        r#"
#[cfg(not(feature="enabled"))]
compile_error!("missing enabled");
const _: &str = env!("BIRLINN_APP_ID");
const _: () = assert!(env!("BIRLINN_ENV").as_bytes()[0] == b'p');
"#,
    )
    .unwrap();
    assert!(
        Command::new("cargo")
            .current_dir(&dir)
            .args(["generate-lockfile", "--offline"])
            .status()
            .unwrap()
            .success()
    );
    let check = |opts: &[&str]| {
        cli()
            .current_dir(&dir)
            .env("CARGO_NET_OFFLINE", "true")
            .args(["check", "desktop"])
            .args(opts)
            .output()
            .unwrap()
    };
    let valid = check(&["--production"]);
    assert!(valid.status.success(), "{valid:?}");
    assert!(!check(&[]).status.success());
    assert!(!check(&["--features", "--production"]).status.success());
    let compact = check(&["--compact", "--production"]);
    assert!(compact.status.success(), "{compact:?}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn compact_uses_separate_release_artifacts_and_keeps_the_development_id() {
    let dir = std::env::temp_dir().join(format!("birlinn-compact-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::create_dir(dir.join("src")).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        r#"[workspace]
[package]
name="compact-check"
version="0.1.0"
edition="2024"
[features]
sample=[]
"#,
    )
    .unwrap();
    fs::write(
        dir.join("birlinn.toml"),
        r#"[app]
name="Compact"
id="dev.birlinn.compact"
icon="icon.png"
"#,
    )
    .unwrap();
    fs::write(
        dir.join("src/main.rs"),
        r#"fn main() {
            assert!(!cfg!(debug_assertions));
            assert!(cfg!(feature="sample"));
            assert_eq!(env!("BIRLINN_APP_ID"), "dev.birlinn.compact.dev");
            assert_eq!(std::env::var("RUNE_CPU_FIRST").unwrap(), "only");
            println!("compact-ok");
        }"#,
    )
    .unwrap();
    assert!(
        Command::new("cargo")
            .current_dir(&dir)
            .args(["generate-lockfile", "--offline"])
            .status()
            .unwrap()
            .success()
    );
    let result = cli()
        .current_dir(&dir)
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO_TARGET_DIR", dir.join("out"))
        .env("RUNE_CPU_FIRST", "off")
        .args([
            "run",
            "desktop",
            "--compact",
            "--features",
            "sample",
            "--renderer",
            "cpu",
        ])
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    assert!(String::from_utf8_lossy(&result.stdout).contains("compact-ok"));
    assert!(dir.join("out/compact").is_dir());
    #[cfg(target_os = "linux")]
    {
        let binary = fs::read(dir.join("out/compact/compact-check")).unwrap();
        assert!(binary.starts_with(b"\x7fELF"));
        assert!(!binary.windows(8).any(|bytes| bytes == b".symtab\0"));
    }
    #[cfg(target_os = "macos")]
    {
        // Stripping keeps only the exported symbols a Mach-O executable needs.
        let nm = Command::new("nm")
            .arg(dir.join("out/compact/compact-check"))
            .output()
            .unwrap();
        assert!(nm.status.success(), "{nm:?}");
        assert!(!String::from_utf8_lossy(&nm.stdout).contains("compact_check"));
    }
    assert!(!dir.join("out/release").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn renderer_is_only_a_desktop_launch_option() {
    for (command, target) in [
        ("build", "desktop"),
        ("check", "desktop"),
        ("run", "android"),
        ("dev", "web"),
        ("run", "ios"),
    ] {
        let output = cli()
            .args([command, target, "--renderer", "cpu"])
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("--renderer is a launch option"));
    }
}

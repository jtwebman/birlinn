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

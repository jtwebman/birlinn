use std::{ffi::OsString, fs, io::Write, path::Path};

// All starter sources and the icon ship inside the CLI for offline creation.
macro_rules! template {
    ($dir:literal, $($path:literal),*) => {
        &[$(($path,include_str!(concat!("../",$dir,"/",$path)))),*]
    };
}
const COMMON: &[(&str, &str)] = template!(
    "template",
    "Cargo.toml",
    "Cargo.lock",
    "birlinn.toml",
    "build.rs",
    "src/lib.rs",
    "src/main.rs",
    "platforms/web/index.html",
    ".gitignore"
);
const COUNTER: &[(&str, &str)] = template!(
    "template",
    "src/app/mod.rs",
    "src/domain/mod.rs",
    "src/services/mod.rs",
    "src/services/native.rs",
    "src/ui/mod.rs",
    "tests/app.rs",
    "tests/ui.py",
    "i18n/add.en.txt",
    "README.md"
);
const READING: &[(&str, &str)] = template!(
    "reading-list",
    "src/app/mod.rs",
    "src/domain/mod.rs",
    "src/ui/mod.rs",
    "tests/app.rs",
    "README.md"
);

const USAGE: &str = "Usage: birlinn new <path> [--template NAME]
  counter       A button and a typed service (default)
  reading-list  Search, filters, progress and a virtual list";

pub fn dispatch(args: &[OsString]) -> Result<(), String> {
    if let [flag] = args
        && matches!(flag.to_str(), Some("--list" | "--help" | "-h"))
    {
        println!("{USAGE}");
        return Ok(());
    }
    let (path, template) = match args {
        [path] if !path.to_string_lossy().starts_with('-') => (path, "counter"),
        [path, flag, name] if flag == "--template" => (path, name.to_str().ok_or(USAGE)?),
        [flag, name, path] if flag == "--template" => (path, name.to_str().ok_or(USAGE)?),
        _ => return Err(USAGE.into()),
    };
    let files = match template {
        "counter" => COUNTER,
        "reading-list" => READING,
        _ => {
            return Err(format!(
                "unknown template '{template}'. Try birlinn new --list"
            ));
        }
    };
    let dir = Path::new(path);
    let name = dir.file_name().and_then(|s| s.to_str()).unwrap_or_default();
    if !name.starts_with(|c: char| c.is_ascii_alphabetic())
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return Err(
            "start the app name with a letter and use ASCII letters, digits, '-' or '_'".into(),
        );
    }
    let lower = name.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "con"
            | "prn"
            | "aux"
            | "nul"
            | "test"
            | "build"
            | "deps"
            | "examples"
            | "incremental"
            | "birlinn"
            | "rune"
    ) || matches!(
        lower.as_bytes(),
        [b'c', b'o', b'm', b'1'..=b'9'] | [b'l', b'p', b't', b'1'..=b'9']
    ) {
        return Err(format!(
            "'{name}' is reserved. Choose a different app name."
        ));
    }

    // Reserve the directory exclusively. Never merge with an existing project.
    if let Some(parent) = dir.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::create_dir(dir).map_err(|e| format!("cannot create {} ({e})", dir.display()))?;
    let write = |path: &str, data: &[u8]| -> Result<(), String> {
        let dest = dir.join(path);
        fs::create_dir_all(dest.parent().unwrap())
            .and_then(|_| fs::File::create_new(&dest)?.write_all(data))
            .map_err(|e| format!("cannot write {} ({e})", dest.display()))
    };
    // Encode separators distinctly for platforms with stricter identifiers than Cargo.
    let id = format!(
        "dev.birlinn.{}",
        lower
            .replace('x', "xx")
            .replace('-', "xh")
            .replace('_', "xu")
    );
    if template == "reading-list" {
        let spec = include_str!("../../testing/reading_list.py")
            .replace("SAMPLE_LIBRARY = True", "SAMPLE_LIBRARY = False");
        write("tests/ui.py", spec.as_bytes())?;
        write(
            "src/services/mod.rs",
            include_bytes!("../template/src/services/native.rs"),
        )?;
    }
    for &(path, source) in COMMON.iter().chain(files) {
        let contents = source
            .replace("birlinn-example", name)
            .replace("First Birlinn app", name)
            .replace("dev.birlinn.example", &id);
        let contents = if template == "reading-list" && path == "Cargo.toml" {
            contents
                .replace("[features]", "[features]\nsample-library = []")
                .replace("\"text-edit\"]", "\"text-edit\", \"virtual-list\"]")
        } else {
            contents
        };
        write(path, contents.as_bytes())?;
    }
    write("LICENSE", include_bytes!("../../LICENSE"))?;
    write(
        "assets/icon.png",
        include_bytes!("../../assets/birlinn.png"),
    )?;
    println!(
        "Created {} ({template}). Open that directory and run:\n  birlinn test\n  birlinn dev desktop\nEdit src/ui/mod.rs to change the view.",
        dir.display()
    );
    Ok(())
}

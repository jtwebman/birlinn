use std::{fs, io::Write, path::Path};

// All starter sources and the icon ship inside the CLI for offline creation.
macro_rules! template {
    ($($path:literal),*) => {
        &[$(($path,include_str!(concat!("../template/",$path)))),*]
    };
}
const STARTER: &[(&str, &str)] = template!(
    "Cargo.toml",
    "Cargo.lock",
    "birlinn.toml",
    "build.rs",
    "src/lib.rs",
    "src/main.rs",
    "src/app/mod.rs",
    "src/domain/mod.rs",
    "src/services/mod.rs",
    "src/ui/mod.rs",
    "tests/app.rs",
    "i18n/add.en.txt",
    "platforms/web/index.html",
    "README.md",
    ".gitignore"
);

pub fn create(dir: &Path) -> Result<(), String> {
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
    for &(path, source) in STARTER {
        let contents = source
            .replace("birlinn-example", name)
            .replace("First Birlinn app", name)
            .replace("dev.birlinn.example", &id);
        write(path, contents.as_bytes())?;
    }
    write("LICENSE", include_bytes!("../../LICENSE"))?;
    write(
        "assets/icon.png",
        include_bytes!("../../assets/birlinn.png"),
    )?;
    println!(
        "Created {}. Open that directory and run:\n  birlinn test\n  birlinn run",
        dir.display()
    );
    Ok(())
}

use std::{fs, io::Write, path::Path};

// Compile in the same pinned source and lockfile as the website's ZIP.
const STARTER: [(&str, &str); 6] = [
    ("Cargo.toml", include_str!("../../site/starter/Cargo.toml")),
    ("Cargo.lock", include_str!("../../site/starter/Cargo.lock")),
    (
        "src/main.rs",
        include_str!("../../site/starter/src/main.rs"),
    ),
    ("README.md", include_str!("../../site/starter/README.md")),
    (".gitignore", include_str!("../../site/starter/.gitignore")),
    ("LICENSE", include_str!("../../LICENSE")),
];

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
    fs::create_dir(dir.join("src")).map_err(|e| e.to_string())?;
    for (path, source) in STARTER {
        let dest = dir.join(path);
        let contents = match path {
            "Cargo.toml" | "Cargo.lock" => {
                source.replace("name = \"first-birlinn\"", &format!("name = \"{name}\""))
            }
            "src/main.rs" | "README.md" => source.replace("First Birlinn app", name),
            _ => source.to_owned(),
        };
        fs::File::create_new(&dest)
            .and_then(|mut f| f.write_all(contents.as_bytes()))
            .map_err(|e| format!("cannot write {} ({e})", dest.display()))?;
    }
    println!(
        "Created {}. Open that directory and run:\n  birlinn test\n  birlinn run",
        dir.display()
    );
    Ok(())
}

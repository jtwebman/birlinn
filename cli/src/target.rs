use crate::{
    Result, android, checked, ios,
    project::{Options, Project, WASM},
    web,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::atomic::Ordering,
    thread,
    time::{Duration, SystemTime},
};

pub fn dispatch(cmd: &str, platform: &str, args: &[String]) -> Result<()> {
    let platform = if platform == "desktop" {
        env::consts::OS
    } else {
        platform
    };
    let (file, args) = if matches!(cmd, "snap" | "inspect") {
        let ext = if cmd == "snap" { ".png" } else { ".xml" };
        let (file, args) = args
            .split_first()
            .filter(|(p, _)| p.ends_with(ext))
            .ok_or_else(|| format!("expected an output {ext} file"))?;
        (Some(file.as_str()), args)
    } else {
        (None, args)
    };
    let mut opt = Options::parse(args)?;
    let desktop = platform == env::consts::OS;
    if !desktop && !matches!(platform, "ios" | "android" | "web") {
        return Err(format!("run {platform} builds on a {platform} host"));
    }
    if opt.hot && !(desktop && cmd == "dev" && !opt.release) {
        return Err("--hot needs dev on a desktop host in debug mode".into());
    }
    if (opt.physical && platform != "ios")
        || (opt.abi.is_some() && platform != "android")
        || (opt.port.is_some() && platform != "web")
        || ((opt.device.is_some() || opt.emulator.is_some())
            && !matches!(platform, "android" | "ios"))
        || (!opt.args.is_empty() && !desktop)
    {
        return Err(format!("incompatible options for {platform}"));
    }
    let mut p = Project::load(platform, opt.clone())?;
    // During a watch session never redirect a rebuild to a newly attached phone.
    if cmd == "dev"
        && matches!(platform, "android" | "ios")
        && opt.emulator.is_none()
        && opt.device.is_none()
    {
        opt.device = Some(if platform == "android" {
            crate::tools::android_device(&opt)?
        } else {
            crate::ios::destination(&opt)?
        });
        p.opt.device.clone_from(&opt.device);
    }
    if matches!(cmd, "logs" | "snap" | "inspect") {
        return match platform {
            "android" => android::diagnostics(cmd, &p, file),
            "ios" => ios::diagnostics(cmd, &p, file),
            _ => Err(
                "use snap <file.png> for desktop. Desktop logs stream in the run terminal".into(),
            ),
        };
    }
    if cmd == "tree" || cmd == "permissions" {
        let host = crate::output(Command::new("rustc").arg("-vV"))?;
        let t = match platform {
            "android" => android::triple(p.opt.abi.as_deref().unwrap_or("arm64-v8a"))?,
            "ios" => ios::triple(&p.opt),
            "web" => WASM,
            _ => host
                .lines()
                .find_map(|s| s.strip_prefix("host: "))
                .ok_or("missing Rust host")?,
        };
        if cmd == "tree" {
            return checked(&mut p.cargo("tree", Some(t)));
        }
        let mut features = p.metadata(t)?.features("birlinn-native");
        features.retain(|name| name != "default");
        println!(
            "{} ({}, {t})\nNative features: {}",
            p.id,
            p.env,
            if features.is_empty() {
                "none".to_owned()
            } else {
                features.join(", ")
            }
        );
        if platform == "android" {
            android::report(&features, p.internet)
        } else {
            println!(
                "Provider availability depends on the host. No Android manifest on this target."
            )
        }
        return Ok(());
    }
    if opt.hot {
        let mut rune = Command::new("rune");
        p.configure(&mut rune);
        rune.args(["dev", "--mode", "hot"]);
        if !p.opt.features.is_empty() {
            rune.arg("--features").arg(p.opt.features.join(","));
        }
        if !opt.args.is_empty() {
            rune.arg("--").args(&opt.args);
        }
        return checked(&mut rune);
    }
    let watch = cmd == "dev";
    let mut child = None;
    let mut revision: Option<(u16, String, std::sync::Arc<std::sync::atomic::AtomicUsize>)> = None;
    let mut last = snapshot();
    let mut current = Ok(p);
    loop {
        let result = current.and_then(|p| match platform {
            "android" => android::build(&p, cmd != "build"),
            "ios" => ios::build(&p, cmd != "build"),
            "web" => {
                web::build(&p)?;
                if cmd != "build" {
                    if let Some((port, ref app, ref n)) = revision {
                        if port != p.port || app != &p.id {
                            return Err("restart dev to change web port or app ID".into());
                        }
                        n.fetch_add(1, Ordering::Release);
                    } else {
                        revision = Some((p.port, p.id.clone(), web::serve(&p, watch)?));
                    }
                }
                Ok(())
            }
            _ => desktop_build(&p, cmd, &mut child),
        });
        if !watch {
            return result;
        }
        if let Err(e) = result {
            eprintln!("birlinn: {e}")
        }
        println!("Watching the app for changes. Press Ctrl+C to stop.");
        loop {
            thread::sleep(Duration::from_millis(450));
            let next = snapshot();
            if last != next {
                last = next;
                break;
            }
        }
        current = Project::load(platform, opt.clone());
    }
}
fn desktop_build(p: &Project, cmd: &str, child: &mut Option<Child>) -> Result<()> {
    if let Some(mut old) = child.take() {
        let _ = old.kill();
        let _ = old.wait();
    }
    checked(p.cargo("build", None).args(["--bin", &p.package]))?;
    if cmd == "build" {
        return Ok(());
    }
    let exe = p
        .target
        .join(p.profile())
        .join(format!("{}{}", p.package, env::consts::EXE_SUFFIX));
    let mut app = Command::new(exe);
    p.configure(&mut app);
    app.args(&p.opt.args);
    if cmd == "dev" {
        *child = Some(app.spawn().map_err(|e| e.to_string())?);
        Ok(())
    } else {
        checked(&mut app)
    }
}
type Stamp = (PathBuf, SystemTime, u64);
fn snapshot() -> Vec<Stamp> {
    fn visit(path: &Path, files: &mut Vec<Stamp>) {
        let Ok(meta) = path.symlink_metadata() else {
            return;
        };
        if meta.is_file() {
            if let Ok(m) = meta.modified() {
                files.push((path.into(), m, meta.len()))
            }
        } else if meta.is_dir() {
            for entry in fs::read_dir(path).into_iter().flatten().flatten() {
                visit(&entry.path(), files)
            }
        }
    }
    let mut files = vec![];
    for path in [
        "src",
        "assets",
        "platforms",
        "i18n",
        "Cargo.toml",
        "Cargo.lock",
        "birlinn.toml",
        "build.rs",
    ] {
        visit(Path::new(path), &mut files)
    }
    files.sort();
    files
}

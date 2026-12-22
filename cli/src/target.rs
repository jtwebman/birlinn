use crate::{
    Result, android, checked, ios,
    project::{Options, Project, WASM},
    web,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Child, Command},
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
    if opt.cpu_first.is_some() && !(desktop && matches!(cmd, "run" | "dev")) {
        return Err("--renderer is a launch option for desktop run or dev".into());
    }
    if opt.compact && !matches!(cmd, "build" | "run" | "dev" | "check") {
        return Err("--compact needs build, run, dev or check".into());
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
    if cmd == "check" {
        if opt.device.is_some()
            || opt.emulator.is_some()
            || opt.port.is_some()
            || !opt.args.is_empty()
        {
            return Err("check compiles Rust without launching an app. Omit device, emulator, port and app arguments".into());
        }
        if platform == "android" {
            return android::check(&p);
        }
        let triple = match platform {
            "web" => Some(WASM),
            "ios" => {
                crate::tools::apple()?;
                Some(ios::triple(&opt))
            }
            _ => None,
        };
        if let Some(t) = triple {
            crate::tools::target(t)?;
        }
        let mut check = p.cargo("check", triple);
        if !desktop {
            check.arg("--lib");
        }
        return checked(&mut check);
    }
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
            android::report(&features, p.internet, &p.id)
        } else {
            println!(
                "Provider availability depends on the host. No Android manifest on this target."
            )
        }
        return Ok(());
    }
    if opt.hot {
        let mut rune = Command::new("rune");
        p.configure_launch(&mut rune);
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
    let mut revision: Option<(u16, String, web::Preview)> = None;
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
                        n.update(true);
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
            if let Some((_, _, preview)) = &revision {
                preview.update(false);
            }
            eprintln!("birlinn: {platform} update failed ({e}). Fix the error and save to retry.");
        }
        println!("Watching the app for changes. Press Ctrl+C to stop.");
        loop {
            thread::sleep(Duration::from_millis(450));
            if let Some(app) = &mut child
                && let Some(status) = app.try_wait().map_err(|e| e.to_string())?
            {
                if !status.success() {
                    eprintln!(
                        "birlinn: app exited with {status}. See the output above. Save a change to restart."
                    );
                }
                child = None;
            }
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
    // A compiler error should leave the last working app running.
    checked(p.cargo("build", None).args(["--bin", &p.package]))?;
    if cmd == "build" {
        return Ok(());
    }
    let exe = p
        .target
        .join(p.profile())
        .join(format!("{}{}", p.package, env::consts::EXE_SUFFIX));
    if let Some(mut old) = child.take() {
        let _ = old.kill();
        let _ = old.wait();
    }
    // The Windows loader locks a running .exe. Keep Cargo's artifact writable.
    #[cfg(windows)]
    let exe = if cmd == "dev" {
        let copy = exe.with_extension("dev.exe");
        fs::copy(&exe, &copy).map_err(|e| format!("copy {} for dev ({e})", exe.display()))?;
        copy
    } else {
        exe
    };
    let mut app = Command::new(exe);
    p.configure_launch(&mut app);
    app.args(&p.opt.args);
    if cmd == "dev" {
        if env::var_os("RUST_BACKTRACE").is_none() {
            app.env("RUST_BACKTRACE", "1");
        }
        let process = app
            .spawn()
            .map_err(|e| format!("start {} ({e})", p.package))?;
        println!(
            "Running {} (PID {}). Attach a debugger to this process.",
            p.package,
            process.id()
        );
        *child = Some(process);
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

use crate::{Result, checked, output, project::Options};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};

fn existing(values: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    values.into_iter().find(|p| p.is_file())
}
fn path(name: &str) -> Option<PathBuf> {
    existing(env::split_paths(&env::var_os("PATH").unwrap_or_default()).map(|p| p.join(name)))
}
fn executable(name: &str) -> String {
    format!("{name}{}", env::consts::EXE_SUFFIX)
}
fn dirs(root: &Path) -> Vec<PathBuf> {
    let mut list: Vec<_> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    list.sort();
    list.reverse();
    list
}
pub fn sdk() -> Result<PathBuf> {
    let mut choices: Vec<_> = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .iter()
        .filter_map(env::var_os)
        .map(PathBuf::from)
        .collect();
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        choices.push(PathBuf::from(local).join("Android/Sdk"));
    }
    if let Some(home) = env::var_os("HOME") {
        let h = PathBuf::from(home);
        choices.extend([h.join("Library/Android/sdk"), h.join("Android/Sdk")]);
    }
    choices
        .into_iter()
        .find(|p| p.is_dir())
        .ok_or_else(|| "install Android SDK 36 and set ANDROID_HOME".into())
}
fn sdk_tool(folder: &str, name: &str) -> Result<PathBuf> {
    let exe = executable(name);
    path(&exe)
        .or_else(|| existing([sdk().ok()?.join(folder).join(exe)]))
        .ok_or_else(|| format!("install Android SDK {folder} ({name})"))
}
pub fn adb() -> Result<Command> {
    Ok(Command::new(sdk_tool("platform-tools", "adb")?))
}
fn emulator() -> Result<Command> {
    Ok(Command::new(sdk_tool("emulator", "emulator")?))
}

pub struct Android {
    pub root: PathBuf,
    pub ndk: PathBuf,
    pub java: PathBuf,
    pub gradle: PathBuf,
    pub build: PathBuf,
}
impl Android {
    pub fn find() -> Result<Self> {
        let root = sdk()?;
        if !root.join("platforms/android-36/android.jar").is_file() {
            return Err("install Android SDK platform 36".into());
        }
        let ndk = env::var_os("ANDROID_NDK_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| root.join("ndk/29.0.14206865"));
        if !ndk.join("toolchains/llvm").is_dir() {
            return Err("install NDK 29.0.14206865 or set ANDROID_NDK_HOME".into());
        }
        let build = dirs(&root.join("build-tools"))
            .into_iter()
            .find(|p| p.join(executable("aapt")).exists())
            .ok_or("install Android SDK build-tools")?;
        let javac = executable("javac");
        let mut jdk: Vec<PathBuf> = ["JAVA_HOME", "JAVA_HOME_21_X64"]
            .iter()
            .filter_map(env::var_os)
            .map(PathBuf::from)
            .collect();
        if let Some(programs) = env::var_os("ProgramFiles") {
            let base = PathBuf::from(programs).join("Android");
            jdk.extend(dirs(&base.join("openjdk")));
            jdk.push(base.join("Android Studio/jbr"));
        }
        jdk.push("/Applications/Android Studio.app/Contents/jbr/Contents/Home".into());
        let java = jdk
            .into_iter()
            .find(|j| j.join("bin").join(&javac).exists())
            .or_else(|| {
                Some(
                    path(&javac)?
                        .canonicalize()
                        .ok()?
                        .parent()?
                        .parent()?
                        .to_owned(),
                )
            })
            .ok_or("install JDK 21 and set JAVA_HOME")?;
        let g = if cfg!(windows) {
            "gradle.bat"
        } else {
            "gradle"
        };
        let gradle = env::var_os("GRADLE_HOME")
            .map(|p| PathBuf::from(p).join("bin").join(g))
            .filter(|p| p.exists())
            .or_else(|| path(g))
            .or_else(|| {
                let cache = env::var_os("GRADLE_USER_HOME")
                    .map(PathBuf::from)
                    .or_else(|| Some(env::home_dir()?.join(".gradle")))?;
                existing(
                    dirs(&cache.join("wrapper/dists/gradle-9.8.1-bin"))
                        .into_iter()
                        .map(|d| d.join("gradle-9.8.1/bin").join(g)),
                )
            })
            .ok_or("install Gradle 9.8.1 or set GRADLE_HOME")?;
        Ok(Self {
            root,
            ndk,
            build,
            java,
            gradle,
        })
    }
    pub fn command(&self, exe: &Path) -> Command {
        let mut c = Command::new(exe);
        c.env("JAVA_HOME", &self.java)
            .env("ANDROID_HOME", &self.root)
            .env("ANDROID_NDK_HOME", &self.ndk);
        c
    }
}

pub fn target(triple: &str) -> Result<()> {
    let lib = output(Command::new("rustc").args(["--target", triple, "--print", "target-libdir"]))?;
    if !Path::new(lib.trim()).is_dir() {
        return Err(format!(
            "missing Rust target. Run rustup target add {triple}"
        ));
    }
    Ok(())
}
pub fn apple() -> Result<()> {
    if !cfg!(target_os = "macos") {
        return Err("iOS requires a Mac with Xcode. Run this command on macOS".into());
    }
    checked(Command::new("xcrun").args(["--sdk", "iphonesimulator", "--show-sdk-path"]))
}
pub fn doctor(platform: &str) -> Result<()> {
    match platform {
        "android" => {
            let sdk = Android::find()?;
            println!(
                "SDK {}\nNDK {}\nGradle {}\nJDK {}",
                sdk.root.display(),
                sdk.ndk.display(),
                sdk.gradle.display(),
                sdk.java.display()
            );
            checked(adb()?.arg("version"))?;
            checked(
                sdk.command(&sdk.java.join("bin").join(executable("javac")))
                    .arg("-version"),
            )?;
            for arch in [
                "aarch64-linux-android",
                "thumbv7neon-linux-androideabi",
                "x86_64-linux-android",
            ] {
                match target(arch) {
                    Ok(()) => println!("{arch} OK"),
                    Err(e) => println!("{e}"),
                }
            }
            target("aarch64-linux-android").or_else(|_| target("x86_64-linux-android"))
        }
        "web" => {
            target(crate::project::WASM)?;
            let version = output(Command::new("wasm-bindgen").arg("--version"))?;
            if version.split_whitespace().last() != Some("0.2.130") {
                return Err("run cargo install wasm-bindgen-cli --version 0.2.130 --locked".into());
            }
            println!("{}", version.trim());
            Ok(())
        }
        "ios" => {
            apple()?;
            target(crate::ios::sim_target())
        }
        p if p == env::consts::OS || p == "desktop" => crate::doctor(),
        _ => Err(format!("cannot build {platform} on {}", env::consts::OS)),
    }
}

#[derive(Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub state: String,
    pub info: String,
}
pub fn parse_devices(text: &str) -> Vec<Device> {
    text.lines()
        .filter_map(|line| {
            if line.starts_with("List of devices") || line.starts_with('*') {
                return None;
            }
            let mut words = line.split_whitespace();
            Some(Device {
                id: words.next()?.into(),
                state: words.next()?.into(),
                info: words.collect::<Vec<_>>().join(" "),
            })
        })
        .collect()
}
// Retry only a failure to reach the local ADB server. Once it has accepted a
// command (including a failed installation), preserve its result verbatim.
pub fn adb_bytes(cmd: &mut Command) -> Result<Vec<u8>> {
    for attempt in 0..3 {
        let out = cmd.output().map_err(|e| format!("start adb ({e})"))?;
        if out.status.success() {
            return Ok(out.stdout);
        }
        let error = String::from_utf8_lossy(&out.stderr);
        if attempt < 2
            && [
                "cannot connect to daemon",
                "failed to start daemon",
                "could not read ok from ADB Server",
            ]
            .iter()
            .any(|s| error.contains(s))
        {
            thread::sleep(Duration::from_millis(600));
            continue;
        }
        return Err(format!(
            "adb failed. {error}{}",
            String::from_utf8_lossy(&out.stdout)
        ));
    }
    unreachable!()
}
pub fn adb_text(cmd: &mut Command) -> Result<String> {
    Ok(String::from_utf8_lossy(&adb_bytes(cmd)?).into_owned())
}
fn phones() -> Result<Vec<Device>> {
    Ok(parse_devices(&adb_text(adb()?.args(["devices", "-l"]))?))
}
pub fn devices() -> Result<()> {
    println!("desktop  {} ({})", env::consts::OS, env::consts::ARCH);
    println!(
        "web      {}",
        if doctor_available("web") {
            "localhost"
        } else {
            "run birlinn doctor web"
        }
    );
    match phones() {
        Ok(items) => {
            for d in items {
                println!("android  {}  {}  {}", d.id, d.state, d.info)
            }
        }
        Err(e) => println!("android  {e}"),
    }
    if let Ok(avds) = emulator().and_then(|mut e| output(e.arg("-list-avds"))) {
        for avd in avds.lines() {
            println!("avd      {avd}")
        }
    }
    if cfg!(target_os = "macos") {
        crate::ios::devices()?
    } else {
        println!("ios      requires macOS and Xcode")
    }
    Ok(())
}
fn doctor_available(platform: &str) -> bool {
    platform == "web"
        && path(&executable("wasm-bindgen")).is_some()
        && target(crate::project::WASM).is_ok()
}
fn select(items: &[Device], id: Option<&str>) -> Result<String> {
    let mut usable = items
        .iter()
        .filter(|d| d.state == "device" && id.is_none_or(|s| d.id == s));
    let found = usable
        .next()
        .ok_or("no matching online device. Check birlinn devices or use --emulator NAME")?;
    if usable.next().is_some() {
        return Err("multiple Android devices. Choose one with --device SERIAL".into());
    }
    Ok(found.id.clone())
}
pub fn on(id: &str) -> Result<Command> {
    let mut cmd = adb()?;
    cmd.args(["-s", id]);
    Ok(cmd)
}
pub fn android_device(options: &Options) -> Result<String> {
    let Some(name) = options.emulator.as_deref() else {
        return select(&phones()?, options.device.as_deref());
    };
    let mut started = false;
    for _ in 0..90 {
        let mut found = false;
        for d in phones()?
            .iter()
            .filter(|p| p.id.starts_with("emulator-") && p.state == "device")
        {
            let mut running =
                adb_text(on(&d.id)?.args(["shell", "getprop", "ro.boot.qemu.avd_name"]))?;
            if running.trim().is_empty() {
                running = adb_text(on(&d.id)?.args(["emu", "avd", "name"]))?;
            }
            if running.lines().next().map(str::trim) == Some(name) {
                found = true;
                if adb_text(on(&d.id)?.args(["shell", "getprop", "sys.boot_completed"]))?.trim()
                    == "1"
                {
                    return Ok(d.id.clone());
                }
            }
        }
        if !started && !found {
            if !output(emulator()?.arg("-list-avds"))?
                .lines()
                .any(|s| s.trim() == name)
            {
                return Err("unknown AVD. See birlinn devices".into());
            }
            emulator()?
                .args(["-avd", name])
                .spawn()
                .map_err(|e| e.to_string())?;
            started = true;
        }
        thread::sleep(Duration::from_secs(2));
    }
    Err("emulator did not finish booting".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn choose_only_online_device() {
        let mut d = parse_devices(
            "List of devices attached\r\n* daemon started\nfirst offline\r\nsecond device model:Tablet\nthird unauthorized\n",
        );
        assert_eq!(select(&d, None).unwrap(), "second");
        assert!(select(&d, Some("first")).is_err());
        d[0].state = "device".into();
        assert!(select(&d, None).is_err());
        assert_eq!(select(&d, Some("first")).unwrap(), "first");
    }
}

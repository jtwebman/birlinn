use crate::{Result, output};
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

pub const WASM: &str = "wasm32-unknown-unknown";

#[derive(Debug, Default, Clone)]
pub struct Options {
    pub device: Option<String>,
    pub emulator: Option<String>,
    pub abi: Option<String>,
    pub features: Vec<String>,
    pub port: Option<u16>,
    pub production: bool,
    pub alpha: bool,
    pub release: bool,
    pub compact: bool,
    pub physical: bool,
    pub hot: bool,
    pub cpu_first: Option<&'static str>,
    pub args: Vec<String>,
}
impl Options {
    pub fn parse(args: &[String]) -> Result<Self> {
        let mut opt = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mut value = || {
                args.next()
                    .filter(|value| !value.is_empty() && !value.starts_with('-'))
                    .cloned()
                    .ok_or_else(|| format!("{arg} requires a value"))
            };
            match arg.as_str() {
                "--device" | "-d" => opt.device = Some(value()?),
                "--emulator" => opt.emulator = Some(value()?),
                "--abi" => opt.abi = Some(value()?),
                "--features" | "-F" => opt.features.extend(value()?.split(',').map(str::to_owned)),
                "--port" => opt.port = Some(value()?.parse().map_err(|_| "invalid port")?),
                "--alpha" => {
                    opt.alpha = true;
                    opt.release = true
                }
                "--production" => opt.production = true,
                "--release" => opt.release = true,
                "--compact" => {
                    opt.compact = true;
                    opt.release = true;
                }
                "--physical" => opt.physical = true,
                "--hot" => opt.hot = true,
                "--renderer" => {
                    opt.cpu_first = Some(match value()?.as_str() {
                        "cpu" => "only",
                        "auto" => "auto",
                        "gpu" => "off",
                        _ => return Err("--renderer expects cpu, auto or gpu".into()),
                    });
                }
                "--locked" => {}
                "--" => {
                    opt.args = args.cloned().collect();
                    break;
                }
                _ => return Err(format!("unknown target option '{arg}'. Try birlinn --help")),
            }
        }
        if opt.emulator.is_some() && (opt.device.is_some() || opt.physical) {
            return Err("choose either --emulator or --device".into());
        }
        Ok(opt)
    }
}

pub fn valid_id(id: &str) -> bool {
    id.contains('.')
        && id.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_alphabetic())
                && part.chars().all(|c| c.is_ascii_alphanumeric())
        })
}

/// A URL scheme an app opens: a letter, then letters, digits, `+`, `-` or
/// `.`, lowercase as Android matches them; never the web's own, which need
/// verified app links.
pub fn valid_scheme(scheme: &str) -> bool {
    scheme.starts_with(|c: char| c.is_ascii_lowercase())
        && scheme
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+-.".contains(c))
        && !["http", "https", "file", "content", "intent"].contains(&scheme)
}

/// A `scheme://host` redirect, split.
pub fn redirect(entry: &str) -> Option<(String, String)> {
    let (scheme, host) = entry.split_once("://")?;
    let host_ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-.".contains(c));
    (valid_scheme(scheme) && host_ok).then(|| (scheme.to_owned(), host.to_owned()))
}

/// Android 12L, the oldest version the generated host and providers are tested on.
pub const DEFAULT_MIN_SDK: u32 = 32;

/// Android 8, the oldest version for phones and for the providers that only phones need. Fire OS 5
/// and 6 are older, and people still use their TV sticks.
pub const PHONE_MIN_SDK: u32 = 26;

/// Reads `min_sdk`. Fire OS 5 is 22, and the host targets 36.
fn min_sdk(value: Option<i64>, tv: bool) -> Result<u32> {
    let level = value
        .and_then(|v| u32::try_from(v).ok())
        .filter(|v| (22..=36).contains(v))
        .ok_or("android.min_sdk must be an API level from 22 to 36")?;
    if level < PHONE_MIN_SDK && !tv {
        return Err("android.min_sdk below 26 is for Fire OS 5 and 6: it needs tv = true".into());
    }
    Ok(level)
}

pub struct Project {
    pub opt: Options,
    pub name: String,
    pub id: String,
    pub env: String,
    pub api: String,
    pub icon: PathBuf,
    pub package: String,
    pub version: String,
    pub lib: String,
    pub target: PathBuf,
    pub port: u16,
    pub internet: bool,
    /// The folder of launcher icons the app can switch to, from `icons` in `[android]`: one
    /// folder of adaptive icon layers per icon, named by its id.
    pub icons: Option<PathBuf>,
    /// The folder of `<id>.png` home-screen icons the app can switch to, from `icons` in `[ios]`.
    pub ios_icons: Option<PathBuf>,
    /// The status-bar icon for the app's notifications, from `notification_icon` in
    /// `[android]`: a white silhouette as a vector drawable, a PNG or a WebP.
    pub notification_icon: Option<PathBuf>,
    /// The oldest Android API level the app installs on, from `min_sdk` in `[android]`.
    pub min_sdk: u32,
    /// Whether the app also appears on Android TV and Fire TV home screens, from `tv` in
    /// `[android]`.
    pub tv: bool,
    /// The 320x180 home-screen picture for a TV, from `banner` in `[android]`.
    pub banner: Option<PathBuf>,
    /// Whether the device shows video itself, behind Rune, from `video_layer` in `[android]`.
    pub video_layer: bool,
    /// The folder of `<lang>.lproj` folders for the iOS bundle, from `strings` in `[ios]`.
    pub strings: Option<PathBuf>,
    /// URL schemes the app opens, from `schemes` in `[app]`, the profile and
    /// the platform.
    pub schemes: Vec<String>,
    /// Where a sign-in in the browser tab comes back to, `(scheme, host)` from `redirects` in
    /// `[app]`, the profile and the platform.
    pub redirects: Vec<(String, String)>,
}

fn document(file: &str) -> Result<toml_edit::Document<String>> {
    let raw = fs::read_to_string(file).map_err(|e| {
        if file == "birlinn.toml" && e.kind() == std::io::ErrorKind::NotFound {
            "missing birlinn.toml. Run this command in the app directory or create an app with birlinn new my-app".to_owned()
        } else {
            format!("cannot read {file} ({e})")
        }
    })?;
    toml_edit::Document::parse(raw).map_err(|e| format!("{file}: {e}"))
}

impl Project {
    pub fn load(platform: &str, mut opt: Options) -> Result<Self> {
        let cfg = document("birlinn.toml")?;
        let cargo = document("Cargo.toml")?;
        let field = |group: &str, key: &str| cfg.as_table().get(group)?.get(key);
        let string = |group: &str, key: &str| -> Result<Option<String>> {
            field(group, key)
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .ok_or_else(|| format!("expected string {group}.{key}"))
                })
                .transpose()
        };
        let app = |key: &str| {
            string("app", key)?.ok_or_else(|| format!("missing app.{key} in birlinn.toml"))
        };
        let pkg = |key: &str| {
            cargo
                .as_table()
                .get("package")
                .and_then(|p| p.get(key))
                .and_then(|v| v.as_str())
                .map(str::to_owned)
                .ok_or_else(|| format!("missing package.{key} in Cargo.toml"))
        };
        let package = pkg("name")?;
        let lib = cargo
            .as_table()
            .get("lib")
            .and_then(|l| l.get("name"))
            .and_then(|v| v.as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| package.replace('-', "_"));
        if [&package, &lib].iter().any(|s| {
            s.is_empty()
                || !s
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        }) {
            return Err("expected portable Cargo package and library names".into());
        }
        let profile = if opt.production {
            "production"
        } else {
            "development"
        };
        let base = app("id")?;
        let production = string("production", "id")?.unwrap_or_else(|| base.clone());
        let development = string("development", "id")?.unwrap_or_else(|| format!("{base}.dev"));
        if !valid_id(&production) || !valid_id(&development) || development == production {
            return Err(
                "choose distinct dotted app IDs with alphanumeric segments starting with letters"
                    .into(),
            );
        }
        if opt.alpha && (opt.production || platform != "android") {
            return Err("--alpha is only for Android test builds".into());
        }
        let id = if opt.production {
            production
        } else if opt.alpha {
            format!("{base}.alpha")
        } else {
            development
        };
        if !valid_id(&id) || (!opt.production && string("production", "id")?.as_ref() == Some(&id))
        {
            return Err("invalid or conflicting preview app ID".into());
        }
        for section in ["app", profile, platform] {
            if let Some(features) = field(section, "features") {
                for entry in features.as_array().ok_or("features must be a list")? {
                    opt.features
                        .push(entry.as_str().ok_or("expected a feature name")?.into());
                }
            }
        }
        opt.features.sort();
        opt.features.dedup();
        let list = |key: &str| -> Result<Vec<String>> {
            let mut all = vec![];
            for section in ["app", profile, platform] {
                if let Some(list) = field(section, key) {
                    for entry in list.as_array().ok_or(format!("{key} must be a list"))? {
                        all.push(
                            entry
                                .as_str()
                                .ok_or(format!("expected strings in {key}"))?
                                .to_owned(),
                        );
                    }
                }
            }
            all.sort();
            all.dedup();
            Ok(all)
        };
        let schemes = list("schemes")?;
        if let Some(bad) = schemes.iter().find(|scheme| !valid_scheme(scheme)) {
            return Err(format!("invalid URL scheme {bad:?}"));
        }
        let redirects = list("redirects")?
            .iter()
            .map(|entry| {
                redirect(entry).ok_or(format!(
                    "invalid redirect {entry:?}, expected scheme://host"
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        // Both filters on one link would make Android ask which activity opens it.
        if let Some((scheme, _)) = redirects.iter().find(|(s, _)| schemes.contains(s)) {
            return Err(format!(
                "URL scheme {scheme:?} is in both schemes and redirects; list it in one"
            ));
        }
        if opt.features.iter().any(|s| {
            s.is_empty()
                || s.starts_with('-')
                || !s
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_/".contains(c))
        }) {
            return Err("invalid Cargo feature".into());
        }
        let port = opt.port.unwrap_or(match field("web", "port") {
            Some(p) => p
                .as_integer()
                .and_then(|v| u16::try_from(v).ok())
                .ok_or("invalid web.port")?,
            None => 4188,
        });
        let target = env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("target"));
        let target = env::current_dir().map_err(|e| e.to_string())?.join(target);
        let name = app("name")?;
        if name.trim().is_empty() || name.contains(['\n', '\r', '\0']) {
            return Err("invalid app.name".into());
        }
        let tv = field("android", "tv")
            .map(|v| v.as_bool().ok_or("android.tv must be true or false"))
            .transpose()?
            .unwrap_or(false);
        let banner = field("android", "banner")
            .map(|v| v.as_str().ok_or("android.banner must be a file path"))
            .transpose()?
            .map(PathBuf::from);
        if tv != banner.is_some() {
            return Err("a TV app needs both tv = true and banner in [android]".into());
        }
        let min_sdk = field("android", "min_sdk")
            .map(|v| min_sdk(v.as_integer(), tv))
            .transpose()?
            .unwrap_or(DEFAULT_MIN_SDK);
        Ok(Self {
            opt,
            name,
            id,
            api: string(profile, "api")?.unwrap_or_default(),
            env: profile.into(),
            package,
            version: pkg("version")?,
            lib,
            target,
            port,
            icon: app("icon")?.into(),
            internet: field("android", "internet")
                .map(|v| v.as_bool().ok_or("android.internet must be true or false"))
                .transpose()?
                .unwrap_or(false),
            icons: field("android", "icons")
                .map(|v| v.as_str().ok_or("android.icons must be a folder path"))
                .transpose()?
                .map(PathBuf::from),
            notification_icon: field("android", "notification_icon")
                .map(|v| {
                    v.as_str()
                        .ok_or("android.notification_icon must be a file path")
                })
                .transpose()?
                .map(PathBuf::from),
            min_sdk,
            tv,
            banner,
            video_layer: field("android", "video_layer")
                .map(|v| {
                    v.as_bool()
                        .ok_or("android.video_layer must be true or false")
                })
                .transpose()?
                .unwrap_or(false),
            strings: string("ios", "strings")?.map(PathBuf::from),
            ios_icons: string("ios", "icons")?.map(PathBuf::from),
            schemes,
            redirects,
        })
    }
    pub fn configure(&self, command: &mut Command) {
        command
            .env("BIRLINN_ENV", &self.env)
            .env("BIRLINN_APP_ID", &self.id)
            .env("BIRLINN_API", &self.api)
            .env("BIRLINN_APP_NAME", &self.name);
    }
    pub fn configure_launch(&self, command: &mut Command) {
        self.configure(command);
        if let Some(mode) = self.opt.cpu_first {
            command.env("RUNE_CPU_FIRST", mode);
        }
    }
    pub fn cargo(&self, verb: &str, target: Option<&str>) -> Command {
        let mut c = Command::new("cargo");
        c.arg(verb).arg("--locked");
        self.configure(&mut c);
        let meta = verb == "metadata";
        if meta {
            c.args(["--format-version", "1"]);
        }
        if let Some(t) = target {
            c.arg(if meta {
                "--filter-platform"
            } else {
                "--target"
            })
            .arg(t);
        }
        if !self.opt.features.is_empty() {
            c.arg("--features").arg(self.opt.features.join(","));
        }
        if verb != "tree" && !meta {
            // Native desktop builds pass no target. Every iOS triple contains "-apple-ios".
            let ios = target.is_some_and(|t| t.contains("-apple-ios"));
            let host = target.is_none();
            let fat_lto = ios || host && cfg!(any(target_os = "windows", target_os = "macos"));
            let strip = ios || host && cfg!(any(target_os = "linux", target_os = "macos"));
            if self.opt.compact {
                // Use a separate Cargo output directory, including for older generated apps.
                c.args([
                    "--profile",
                    "compact",
                    "--config",
                    r#"profile.compact.inherits="release""#,
                    "--config",
                    r#"profile.compact.opt-level="s""#,
                    "--config",
                    if fat_lto {
                        r#"profile.compact.lto="fat""#
                    } else {
                        r#"profile.compact.lto="thin""#
                    },
                    "--config",
                    "profile.compact.codegen-units=1",
                ]);
                // Linux and Apple executables otherwise keep a symbol table nothing reads at run
                // time. Android strips its library while packaging, and web builds have no table.
                if strip {
                    c.args(["--config", r#"profile.compact.strip="symbols""#]);
                }
            } else if self.opt.release {
                c.arg("--release");
            }
            c.arg("--target-dir").arg(&self.target);
        }
        c
    }
    pub fn profile(&self) -> &str {
        if self.opt.compact {
            "compact"
        } else if self.opt.release {
            "release"
        } else {
            "debug"
        }
    }
    pub fn metadata(&self, target: &str) -> Result<Metadata> {
        let m = output(&mut self.cargo("metadata", Some(target)))?;
        serde_json::from_str(&m)
            .map(Metadata)
            .map_err(|e| e.to_string())
    }
}

pub struct Metadata(pub Value);
impl Metadata {
    fn package(&self, name: &str) -> Option<&Value> {
        self.0["packages"]
            .as_array()?
            .iter()
            .find(|p| p["name"] == name)
    }
    pub fn directory(&self, name: &str) -> Result<PathBuf> {
        self.package(name)
            .and_then(|p| p["manifest_path"].as_str())
            .and_then(|p| Path::new(p).parent())
            .map(Path::to_owned)
            .ok_or_else(|| format!("no resolved {name} package"))
    }
    pub fn features(&self, name: &str) -> Vec<String> {
        let Some(package) = self.package(name) else {
            return Vec::new();
        };
        self.0["resolve"]["nodes"]
            .as_array()
            .and_then(|nodes| nodes.iter().find(|n| n["id"] == package["id"]))
            .and_then(|p| p["features"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|f| f.as_str().map(str::to_owned))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn min_sdk_stays_within_what_the_tools_build() {
        assert_eq!(min_sdk(Some(28), false), Ok(28));
        assert_eq!(min_sdk(Some(22), true), Ok(22));
        for bad in [None, Some(21), Some(37), Some(-1)] {
            assert!(min_sdk(bad, true).is_err());
        }
        assert!(min_sdk(Some(25), false).is_err(), "only TVs are that old");
    }

    #[test]
    fn renderer_overrides() {
        for (renderer, expected) in [("cpu", "only"), ("auto", "auto"), ("gpu", "off")] {
            let options = Options::parse(&["--renderer", renderer].map(str::to_owned)).unwrap();
            assert_eq!(options.cpu_first, Some(expected));
        }
        assert_eq!(Options::parse(&[]).unwrap().cpu_first, None);
        assert!(Options::parse(&["--renderer", "unknown"].map(str::to_owned)).is_err());
    }
    #[test]
    fn arguments() {
        let opts = Options::parse(
            &[
                "--production",
                "--features",
                "camera,files",
                "--",
                "--hello",
            ]
            .map(str::to_owned),
        )
        .unwrap();
        assert!(opts.production && !opts.release);
        assert_eq!(opts.features, ["camera", "files"]);
        assert_eq!(opts.args, ["--hello"]);
        assert!(Options::parse(&["--device".into()]).is_err());
        assert!(Options::parse(&["--device", "a", "--emulator", "b"].map(str::to_owned)).is_err());
        for bad in ["app", "bad../a", "com.3test", "dev.a;echo", "org."] {
            assert!(!valid_id(bad));
        }
        for good in ["drops-rust", "x", "a1+b.c"] {
            assert!(valid_scheme(good));
        }
        for bad in [
            "", "1a", "Drops", "a b", "a\"", "https", "http", "intent", "a:b",
        ] {
            assert!(!valid_scheme(bad));
        }
        assert_eq!(
            redirect("gotdrops://tidal"),
            Some(("gotdrops".to_owned(), "tidal".to_owned()))
        );
        for bad in [
            "gotdrops",
            "gotdrops://",
            "https://a.com",
            "a://b/c",
            "a://B",
            "a://b\"/>",
        ] {
            assert!(redirect(bad).is_none(), "{bad}");
        }
    }
}

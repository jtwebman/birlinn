use crate::{
    Result, checked, output,
    project::{Options, Project},
    tools,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

pub fn sim_target() -> &'static str {
    if cfg!(target_arch = "x86_64") {
        "x86_64-apple-ios"
    } else {
        "aarch64-apple-ios-sim"
    }
}
pub fn triple(opt: &Options) -> &'static str {
    if opt.physical {
        "aarch64-apple-ios"
    } else {
        sim_target()
    }
}
fn sim() -> Command {
    let mut c = Command::new("xcrun");
    c.arg("simctl");
    c
}
fn device() -> Command {
    let mut c = Command::new("xcrun");
    c.args(["devicectl", "device"]);
    c
}

struct Simulator {
    id: String,
    name: String,
    booted: bool,
    runtime: String,
}
fn parse(list: &str) -> Result<Vec<Simulator>> {
    let json: serde_json::Value = serde_json::from_str(list).map_err(|e| e.to_string())?;
    let mut sims = vec![];
    for (key, list) in json["devices"]
        .as_object()
        .ok_or("unexpected simctl response")?
    {
        if !key.contains(".iOS-") {
            continue;
        }
        for s in list.as_array().ok_or("unexpected simctl device list")? {
            if s["isAvailable"] == false {
                continue;
            }
            sims.push(Simulator {
                id: s["udid"].as_str().ok_or("missing simulator ID")?.into(),
                name: s["name"].as_str().ok_or("missing simulator name")?.into(),
                booted: s["state"] == "Booted",
                runtime: key.split('.').next_back().unwrap().into(),
            });
        }
    }
    Ok(sims)
}
fn list() -> Result<Vec<Simulator>> {
    parse(&output(sim().args(["list", "devices", "available", "-j"]))?)
}
pub fn devices() -> Result<()> {
    for s in list()? {
        println!(
            "ios      {}  {}  {}  {}",
            s.id,
            s.name,
            s.runtime,
            if s.booted { "booted" } else { "available" }
        );
    }
    if let Ok(physical) = output(Command::new("xcrun").args(["devicectl", "list", "devices"])) {
        println!("{physical}")
    }
    Ok(())
}
fn select(sims: Vec<Simulator>, id: Option<&str>) -> Result<String> {
    let mut options: Vec<_> = sims
        .into_iter()
        .filter(|s| id.is_none_or(|id| s.id == id || s.name == id))
        .collect();
    if options.len() > 1 && id.is_none() {
        options.retain(|s| s.booted)
    }
    if options.len() != 1 {
        return Err("choose one iOS simulator with --device UDID. See birlinn devices".into());
    }
    Ok(options.remove(0).id)
}
pub fn destination(o: &Options) -> Result<String> {
    if o.physical {
        return o
            .device
            .clone()
            .ok_or_else(|| "pass --physical --device UDID for a paired iPhone".into());
    }
    select(list()?, o.device.as_deref().or(o.emulator.as_deref()))
}
pub fn build(p: &Project, launch: bool) -> Result<()> {
    tools::apple()?;
    let t = triple(&p.opt);
    tools::target(t)?;
    let id = launch.then(|| destination(&p.opt)).transpose()?;
    let mode = if p.opt.physical {
        "device"
    } else if t.starts_with("x86_64") {
        "sim-x86_64"
    } else {
        "sim"
    };
    let folder = p
        .target
        .join("birlinn/ios")
        .join(&p.id)
        .join(mode)
        .join(p.profile());
    let root = p.metadata(t)?.directory("rune")?;
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    let mut bundle = Command::new("bash");
    bundle
        .arg(root.join("../../scripts/ios-app"))
        .arg("--manifest-path")
        .arg(cwd.join("Cargo.toml"))
        .args([
            "--package",
            &p.package,
            "--bin",
            &p.package,
            "--name",
            &p.package,
            "--display-name",
            &p.name,
            "--bundle-id",
            &p.id,
            "--version",
            &p.version,
            "--target",
            mode,
        ])
        .arg("--icon")
        .arg(cwd.join(&p.icon))
        .arg("--binary")
        .arg(p.target.join(t).join(p.profile()).join(&p.package))
        .arg("--out")
        .arg(&folder)
        .arg(if p.opt.release {
            "--release"
        } else {
            "--debug"
        })
        // Signed below, once the URL schemes are in Info.plist.
        .arg("--no-sign");
    let mut sign = Command::new("codesign");
    sign.arg("--force");
    if p.opt.physical {
        for key in ["BIRLINN_IOS_SIGN", "BIRLINN_IOS_PROFILE"] {
            if launch && env::var_os(key).is_none() {
                return Err(format!("set {key} for a signed iPhone install"));
            }
        }
        if let Some(profile) = env::var_os("BIRLINN_IOS_PROFILE") {
            bundle.arg("--provisioning-profile").arg(profile);
        }
        if let Some(entitlements) = env::var_os("BIRLINN_IOS_ENTITLEMENTS") {
            sign.arg("--entitlements").arg(entitlements);
        }
    }
    let identity = match env::var_os("BIRLINN_IOS_SIGN").filter(|_| p.opt.physical) {
        Some(identity) => Some(identity),
        None if p.opt.physical => None,
        None => {
            sign.arg("--timestamp=none");
            Some("-".into())
        }
    };
    let mut cargo = p.cargo("rustc", Some(t));
    cargo
        .arg("-p")
        .arg(&p.package)
        .arg("--bin")
        .arg(&p.package)
        .env("IPHONEOS_DEPLOYMENT_TARGET", "15.0");
    if !p.opt.physical {
        // The simulator reads entitlements from this section, not the ad-hoc signature: without
        // a keychain access group every keychain call fails with errSecMissingEntitlement.
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let entitlements = folder.join("simulator.entitlements");
        fs::write(&entitlements, simulator_entitlements(&p.id)).map_err(|e| e.to_string())?;
        cargo.arg("--").arg("-C").arg(format!(
            "link-arg=-Wl,-sectcreate,__TEXT,__entitlements,{}",
            entitlements.display()
        ));
    }
    checked(&mut cargo)?;
    checked(&mut bundle)?;
    let app = folder.join(format!("{}.app", p.package));
    if !p.schemes.is_empty() {
        checked(
            Command::new("plutil")
                .args(["-insert", "CFBundleURLTypes", "-json"])
                .arg(url_types(&p.id, &p.schemes))
                .arg(app.join("Info.plist")),
        )?;
    }
    let redirect = crate::android::auth_scheme(&p.redirects);
    if !redirect.is_empty() {
        // birlinn-native's web_auth reads it: iOS's sign-in session catches one scheme.
        checked(
            Command::new("plutil")
                .args(["-insert", "BirlinnRedirectScheme", "-string", redirect])
                .arg(app.join("Info.plist")),
        )?;
    }
    if let Some(strings) = &p.strings {
        localize(&cwd.join(strings), &app)?;
    }
    if let Some(icons) = &p.ios_icons {
        alternate_icons(&cwd.join(icons), &app)?;
    }
    if let Some(identity) = identity {
        if p.opt.physical
            && env::var_os("BIRLINN_IOS_ENTITLEMENTS").is_none()
            && let Some(profile) = env::var_os("BIRLINN_IOS_PROFILE")
        {
            sign.arg("--entitlements").arg(profile_entitlements(
                Path::new(&profile),
                &folder,
                &p.id,
            )?);
        }
        checked(sign.arg("--sign").arg(identity).arg(&app))?;
        checked(
            Command::new("codesign")
                .args(["--verify", "--strict"])
                .arg(&app),
        )?;
    }
    println!("{}", app.display());
    if let Some(id) = id {
        if p.opt.physical {
            checked(device().args(["install", "app", "--device", &id]).arg(app))?;
            checked(device().args([
                "process",
                "launch",
                "--terminate-existing",
                "--device",
                &id,
                &p.id,
            ]))?;
        } else {
            checked(sim().args(["bootstatus", &id, "-b"]))?;
            checked(sim().args(["install", &id]).arg(app))?;
            checked(sim().args(["launch", "--terminate-running-process", &id, &p.id]))?;
        }
    }
    Ok(())
}
/// Puts the `<lang>.lproj` folders of `strings` in the bundle, and English's `InfoPlist.strings` in
/// Info.plist itself: iOS ends an app that asks for a permission whose reason isn't there.
fn localize(strings: &Path, app: &Path) -> Result<()> {
    let list = fs::read_dir(strings).map_err(|e| format!("{}: {e}", strings.display()))?;
    for entry in list {
        let folder = entry.map_err(|e| e.to_string())?.path();
        if folder.extension().is_some_and(|e| e == "lproj") {
            checked(Command::new("cp").arg("-R").arg(folder).arg(app))?;
        }
    }
    let english = output(
        Command::new("plutil")
            .args(["-convert", "json", "-o", "-"])
            .arg(strings.join("en.lproj/InfoPlist.strings")),
    )?;
    let english: std::collections::BTreeMap<String, String> =
        serde_json::from_str(&english).map_err(|e| format!("InfoPlist.strings: {e}"))?;
    for (key, text) in english {
        checked(
            Command::new("plutil")
                .args(["-replace", &key, "-string", &text])
                .arg(app.join("Info.plist")),
        )?;
    }
    Ok(())
}
/// Puts each `<id>.png` of `icons` in the bundle at the iPhone's two home-screen sizes and lists it
/// in Info.plist's alternate icons.
fn alternate_icons(icons: &Path, app: &Path) -> Result<()> {
    let list = fs::read_dir(icons).map_err(|e| format!("{}: {e}", icons.display()))?;
    let mut alternates = serde_json::Map::new();
    for entry in list {
        let png = entry.map_err(|e| e.to_string())?.path();
        if png.extension().is_none_or(|e| e != "png") {
            continue;
        }
        let id = png.file_stem().unwrap_or_default().to_string_lossy();
        if !crate::android::icon_id(&id) {
            return Err(format!(
                "ios.icons: {id:?} must be lowercase letters, digits and _, and not {}",
                crate::android::DEFAULT_ICON
            ));
        }
        let bytes = fs::read(&png).map_err(|e| format!("{}: {e}", png.display()))?;
        // A PNG's width and height, and its color type, whose bit 4 is an alpha channel.
        let edge = 180_u32.to_be_bytes();
        if bytes.get(16..24) != Some(&[edge, edge].concat()[..])
            || bytes.get(25).is_none_or(|kind| kind & 4 != 0)
        {
            return Err(format!(
                "ios.icons: {} must be a PNG 180 pixels square with no transparency",
                png.display()
            ));
        }
        fs::write(app.join(format!("{id}60x60@3x.png")), &bytes).map_err(|e| e.to_string())?;
        output(
            Command::new("sips")
                .args(["-z", "120", "120"])
                .arg(&png)
                .arg("--out")
                .arg(app.join(format!("{id}60x60@2x.png"))),
        )?;
        alternates.insert(
            id.to_string(),
            serde_json::json!({ "CFBundleIconFiles": [format!("{id}60x60")] }),
        );
    }
    checked(
        Command::new("plutil")
            .args(["-insert", "CFBundleIcons.CFBundleAlternateIcons", "-json"])
            .arg(serde_json::Value::from(alternates).to_string())
            .arg(app.join("Info.plist")),
    )
}
/// Writes what the provisioning profile allows as the app's entitlements. An iPhone refuses to
/// install an app that is signed without them.
fn profile_entitlements(profile: &Path, folder: &Path, id: &str) -> Result<PathBuf> {
    let plist = folder.join("profile.plist");
    checked(
        Command::new("security")
            .args(["cms", "-D", "-i"])
            .arg(profile)
            .arg("-o")
            .arg(&plist),
    )?;
    let allowed = output(
        Command::new("plutil")
            .args(["-extract", "Entitlements", "xml1", "-o", "-"])
            .arg(&plist),
    )?;
    let file = folder.join("device.entitlements");
    fs::write(&file, for_one_app(&allowed, id)).map_err(|e| e.to_string())?;
    Ok(file)
}
/// A wildcard profile allows `TEAM.*`: the app claims its own ID.
fn for_one_app(allowed: &str, id: &str) -> String {
    allowed.replace(".*</string>", &format!(".{id}</string>"))
}
fn simulator_entitlements(id: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>keychain-access-groups</key><array><string>{id}</string></array>
</dict></plist>
"#
    )
}
/// The app's URL schemes as Info.plist's `CFBundleURLTypes`, so iOS opens their links in it.
fn url_types(id: &str, schemes: &[String]) -> String {
    serde_json::json!([{ "CFBundleURLName": id, "CFBundleURLSchemes": schemes }]).to_string()
}
pub fn diagnostics(cmd: &str, p: &Project, path: Option<&str>) -> Result<()> {
    tools::apple()?;
    if p.opt.physical {
        return Err("use Xcode for physical iPhone logs and screenshots".into());
    }
    let id = destination(&p.opt)?;
    match cmd {
        "snap" => checked(sim().args(["io", &id, "screenshot", path.unwrap()])),
        "logs" => checked(sim().args([
            "spawn",
            &id,
            "log",
            "stream",
            "--predicate",
            &format!("process == '{}'", p.package),
        ])),
        _ => Err("use birlinn inspect tree.json for a portable Rune UI tree".into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simulator_selection() {
        let list = r#"{"devices":{"a.iOS-18":[{"name":"Phone","udid":"i","state":"Booted"},{"name":"Pad","udid":"p"}],"a.tvOS-18":[{"name":"TV","udid":"t"}]}}"#;
        assert_eq!(select(parse(list).unwrap(), None).unwrap(), "i");
        assert_eq!(select(parse(list).unwrap(), Some("Pad")).unwrap(), "p");
        assert!(select(parse(list).unwrap(), Some("TV")).is_err());
    }
    #[test]
    fn an_app_claims_only_its_own_id_of_a_wildcard_profile() {
        let allowed = "<key>application-identifier</key><string>TEAM.*</string><string>TEAM.dev.other</string>";
        assert_eq!(
            for_one_app(allowed, "dev.app"),
            "<key>application-identifier</key><string>TEAM.dev.app</string><string>TEAM.dev.other</string>"
        );
    }
    #[test]
    fn url_schemes_go_in_one_url_type() {
        assert_eq!(
            url_types("dev.app", &["one".into(), "two".into()]),
            r#"[{"CFBundleURLName":"dev.app","CFBundleURLSchemes":["one","two"]}]"#
        );
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn each_icon_goes_in_at_both_sizes_and_a_wrong_one_is_refused() {
        let dir = env::temp_dir().join(format!("birlinn-ios-icons-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (icons, app) = (dir.join("icons"), dir.join("My.app"));
        fs::create_dir_all(&icons).unwrap();
        fs::create_dir_all(&app).unwrap();
        fs::write(
            app.join("Info.plist"),
            "<plist version=\"1.0\"><dict><key>CFBundleIcons</key><dict/></dict></plist>",
        )
        .unwrap();
        let template = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/template.png");
        let draw = |edge: &str, name: &str| {
            // Through JPEG, which has no transparency.
            let flat = dir.join("flat.jpg");
            for (from, format, to) in [
                (&template, "jpeg", &flat),
                (&flat, "png", &icons.join(name)),
            ] {
                output(
                    Command::new("sips")
                        .args(["-s", "format", format, "-z", edge, edge])
                        .arg(from)
                        .arg("--out")
                        .arg(to),
                )
                .unwrap();
            }
        };
        draw("180", "tiger_orchid.png");
        alternate_icons(&icons, &app).unwrap();
        let listed = output(
            Command::new("plutil")
                .args(["-extract", "CFBundleIcons.CFBundleAlternateIcons"])
                .args(["json", "-o", "-"])
                .arg(app.join("Info.plist")),
        )
        .unwrap();
        assert_eq!(
            listed,
            r#"{"tiger_orchid":{"CFBundleIconFiles":["tiger_orchid60x60"]}}"#
        );
        let edge = |scale: &str| {
            let png = fs::read(app.join(format!("tiger_orchid60x60@{scale}.png"))).unwrap();
            u32::from_be_bytes(png[16..20].try_into().unwrap())
        };
        assert_eq!((edge("2x"), edge("3x")), (120, 180));
        draw("90", "small.png");
        assert!(alternate_icons(&icons, &app).is_err());
        fs::remove_file(icons.join("small.png")).unwrap();
        draw("180", "Tiger.png");
        assert!(alternate_icons(&icons, &app).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn the_bundle_gets_every_language_and_english_goes_in_info_plist_too() {
        let dir = env::temp_dir().join(format!("birlinn-strings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (strings, app) = (dir.join("strings"), dir.join("My.app"));
        for (lang, text) in [("en", "To \\\"find\\\" friends"), ("fr", "Pour trouver")] {
            let folder = strings.join(format!("{lang}.lproj"));
            fs::create_dir_all(&folder).unwrap();
            let line = format!("\"NSContactsUsageDescription\" = \"{text}\";\n");
            fs::write(folder.join("InfoPlist.strings"), line).unwrap();
        }
        fs::write(strings.join("notes.txt"), "").unwrap();
        fs::create_dir_all(&app).unwrap();
        fs::write(
            app.join("Info.plist"),
            "<plist version=\"1.0\"><dict><key>CFBundleName</key><string>My</string></dict></plist>",
        )
        .unwrap();
        localize(&strings, &app).unwrap();
        let text = output(
            Command::new("plutil")
                .args(["-extract", "NSContactsUsageDescription", "raw"])
                .arg(app.join("Info.plist")),
        )
        .unwrap();
        assert_eq!(text.trim(), "To \"find\" friends");
        assert!(app.join("fr.lproj/InfoPlist.strings").is_file());
        assert!(!app.join("notes.txt").exists());
        assert!(localize(&dir.join("none"), &app).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}

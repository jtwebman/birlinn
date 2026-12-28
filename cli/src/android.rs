use crate::{
    Result, checked, output,
    project::{Metadata, Project},
    tools::{self, Android, on},
};
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
};

pub fn triple(abi: &str) -> Result<&'static str> {
    match abi {
        "arm64-v8a" => Ok("aarch64-linux-android"),
        "armeabi-v7a" => Ok("thumbv7neon-linux-androideabi"),
        "x86_64" => Ok("x86_64-linux-android"),
        _ => Err(format!(
            "unsupported ABI {abi}. Use arm64-v8a, armeabi-v7a or x86_64"
        )),
    }
}

/// The NDK compiler for a Rust target and the oldest API level the app supports. The NDK names
/// its 32-bit ARM compilers `armv7a`. Rust's `thumbv7neon` is that plus NEON, which the NDK also
/// assumes.
fn clang(triple: &str, min_sdk: u32) -> String {
    let prefix = triple.replace("thumbv7neon-", "armv7a-");
    let suffix = if cfg!(windows) { ".cmd" } else { "" };
    format!("{prefix}{min_sdk}-clang{suffix}")
}

const PERMISSIONS: [(&str, &str); 6] = [
    ("camera", "CAMERA"),
    ("location", "ACCESS_COARSE_LOCATION"),
    ("biometrics", "USE_BIOMETRIC"),
    ("network", "ACCESS_NETWORK_STATE"),
    ("notifications", "POST_NOTIFICATIONS"),
    ("contacts", "READ_CONTACTS"),
];
fn permissions(features: &[String], internet: bool) -> BTreeSet<String> {
    PERMISSIONS
        .iter()
        .filter(|(f, _)| features.iter().any(|s| s == f))
        .map(|(_, p)| format!("android.permission.{p}"))
        .chain(internet.then(|| "android.permission.INTERNET".to_owned()))
        .collect()
}
/// What the merged manifest holds: the app's own permissions and, with push, those
/// firebase-messaging and the libraries it pulls in add.
fn merged(features: &[String], internet: bool, id: &str) -> BTreeSet<String> {
    let mut list = permissions(features, internet);
    if features.iter().any(|f| f == "push") {
        list.extend(
            [
                "android.permission.INTERNET",
                "android.permission.ACCESS_NETWORK_STATE",
                "android.permission.POST_NOTIFICATIONS",
                "android.permission.WAKE_LOCK",
                "com.google.android.c2dm.permission.RECEIVE",
            ]
            .map(str::to_owned),
        );
        list.insert(format!("{id}.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION"));
    }
    list
}
pub fn report(features: &[String], internet: bool, id: &str) {
    let list = merged(features, internet, id);
    if list.is_empty() {
        println!("Android permissions: none")
    }
    for perm in list {
        println!("{perm}")
    }
}
fn io(e: std::io::Error) -> String {
    e.to_string()
}

fn generate(p: &Project, m: &Metadata, stage: &Path, features: &[String]) -> Result<()> {
    let has = |name: &str| features.iter().any(|f| f == name);
    for (path, text) in [
        (
            "settings.gradle",
            include_str!("../android/settings.gradle"),
        ),
        (
            "gradle.properties",
            include_str!("../android/gradle.properties"),
        ),
    ] {
        fs::write(stage.join(path), text).map_err(io)?;
    }
    let mut gradle = include_str!("../android/build.gradle").to_owned();
    let mut services = String::new();
    if has("push") {
        let file = env::var_os("BIRLINN_GOOGLE_SERVICES").ok_or(
            "the push feature needs BIRLINN_GOOGLE_SERVICES, the path to the Firebase project's google-services.json",
        )?;
        let json = fs::read_to_string(&file)
            .map_err(|e| format!("BIRLINN_GOOGLE_SERVICES {} ({e})", file.display()))?;
        let values = stage.join("res/values");
        fs::create_dir_all(&values).map_err(io)?;
        let key = match env::var("BIRLINN_GOOGLE_API_KEY_INDEX") {
            Ok(index) => index
                .parse()
                .map_err(|e| format!("BIRLINN_GOOGLE_API_KEY_INDEX {index:?} ({e})"))?,
            Err(env::VarError::NotPresent) => 0,
            Err(e) => return Err(format!("BIRLINN_GOOGLE_API_KEY_INDEX ({e})")),
        };
        fs::write(
            values.join("google-services.xml"),
            firebase_values(&json, &p.id, key)?,
        )
        .map_err(io)?;
        gradle = gradle.replace("// push: ", "");
        services += r#"<service android:name=".BirlinnPushService" android:exported="false"><intent-filter><action android:name="com.google.firebase.MESSAGING_EVENT" /></intent-filter></service>"#;
    }
    if has("subject-isolation") {
        gradle = gradle.replace("// subject: ", "");
    }
    if has("review") {
        gradle = gradle.replace("// review: ", "");
    }
    fs::write(stage.join("build.gradle"), gradle).map_err(io)?;
    let res = stage.join("res/drawable-nodpi");
    fs::create_dir_all(&res).map_err(io)?;
    fs::copy(&p.icon, res.join("birlinn.png"))
        .map_err(|e| format!("app.icon {} ({e})", p.icon.display()))?;
    let assets = stage.join("assets");
    crate::notices(m, &assets)?;
    if let Some(file) = env::var_os("BIRLINN_NOTICES") {
        fs::copy(file, assets.join("THIRD-PARTY.txt")).map_err(io)?;
    }
    let mut tags = String::new();
    for perm in permissions(features, p.internet) {
        tags += &format!(r#"<uses-permission android:name="{perm}" />"#);
    }
    for hardware in ["camera", "camera.autofocus", "location"] {
        if has(hardware.split('.').next().unwrap()) {
            tags += &format!(
                r#"<uses-feature android:name="android.hardware.{hardware}" android:required="false" />"#
            );
        }
    }
    if let Some(banner) = &p.banner {
        let res = stage.join("res/drawable-xhdpi");
        fs::create_dir_all(&res).map_err(io)?;
        fs::copy(banner, res.join("birlinn_banner.png"))
            .map_err(|e| format!("android.banner {} ({e})", banner.display()))?;
        tags += TV_FEATURES;
    }
    if has("web") {
        // Lets web.kt see which browser opens a sign-in, for the Auth Tab's version check.
        tags += r#"<queries><intent><action android:name="android.intent.action.VIEW" /><category android:name="android.intent.category.BROWSABLE" /><data android:scheme="https" /></intent></queries>"#;
    }
    let icons = match (has("app-icons"), &p.icons) {
        (true, Some(dir)) => launcher_icons(dir, &stage.join("res"))?,
        (false, None) => vec![],
        (true, None) => {
            return Err("the app-icons feature needs icons in [android], a folder of icons".into());
        }
        (false, Some(_)) => {
            return Err("android.icons needs birlinn-native's app-icons feature".into());
        }
    };
    services += &notification_icon(p.notification_icon.as_deref(), &stage.join("res"))?;
    let (launcher, aliases) = if icons.is_empty() {
        (launcher(p.tv), String::new())
    } else {
        // The aliases switch the phone's launcher icon. A TV shows the banner instead.
        let tv = if p.tv { TV_LAUNCHER } else { "" };
        (tv.to_owned(), icon_aliases(&icons))
    };
    let manifest = include_str!("../android/AndroidManifest.xml")
        .replace(
            "<!-- VIDEO -->",
            if p.video_layer { VIDEO_LAYER } else { "" },
        )
        .replace("<!-- LAUNCHER -->", &launcher)
        .replace("<!-- ALIASES -->", &aliases)
        .replace("<!-- PERMISSIONS -->", &tags)
        .replace(
            "<!-- QUERIES -->",
            if has("review") {
                r#"<queries><package android:name="com.android.vending" /></queries>"#
            } else {
                ""
            },
        )
        .replace("<!-- SCHEMES -->", &url_filters(&p.schemes))
        .replace("<!-- REDIRECTS -->", &redirect_activity(&p.redirects))
        .replace("<!-- SERVICES -->", &services)
        .replace("{{banner}}", if p.tv { TV_BANNER } else { "" })
        .replace("{{lib}}", &p.lib)
        .replace("{{name}}", &crate::escape(&p.name));
    fs::write(stage.join("AndroidManifest.xml"), manifest).map_err(io)?;
    let kotlin = stage.join("kotlin");
    fs::create_dir_all(&kotlin).map_err(io)?;
    let mut probes = vec![];
    for (feature, class) in [
        ("camera", "CameraProbe"),
        ("location", "LocationProbe"),
        ("biometrics", "BiometricsProbe"),
    ] {
        if has(feature) {
            probes.push(format!("{class}(this)"));
            let file = format!("{class}.kt");
            fs::copy(
                m.directory("birlinn-native")?.join("android").join(&file),
                kotlin.join(file),
            )
            .map_err(io)?;
        }
    }
    let mut host = include_str!("../android/Activity.kt").to_owned();
    if !probes.is_empty() {
        fs::copy(
            m.directory("birlinn-native")?.join("android/Probe.kt"),
            kotlin.join("Probe.kt"),
        )
        .map_err(io)?;
        host = host
            .replace("// probes: ", "")
            .replace("/* PROBES */", &probes.join(", "));
    }
    if has("notifications")
        || has("sharing")
        || has("web")
        || has("contacts")
        || has("app-icons")
        || has("push")
        || has("review")
    {
        host = host.replace("// binding: ", "");
    }
    if has("android-context") {
        host = host.replace("// context: ", "");
    }
    if has("notifications") {
        host = host.replace("// notifications: ", "");
    }
    if has("sharing") {
        host = host.replace("/* SHARE */", include_str!("../android/share.kt"));
    }
    if has("web") {
        fs::copy(
            m.directory("birlinn-native")?.join("android/WebView.kt"),
            kotlin.join("WebView.kt"),
        )
        .map_err(io)?;
        host = host.replace("// web: ", "").replace(
            "/* WEB */",
            &include_str!("../android/web.kt")
                .replace("{{auth_scheme}}", auth_scheme(&p.redirects)),
        );
    }
    if has("contacts") {
        host = host
            .replace("// contacts: ", "")
            .replace("/* CONTACTS */", include_str!("../android/contacts.kt"));
    }
    if !icons.is_empty() {
        let ids = icons
            .iter()
            .map(|id| format!("{id:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        host = host.replace("// icons: ", "").replace(
            "/* APP_ICONS */",
            &include_str!("../android/app_icons.kt").replace("/* APP_ICONS */", &ids),
        );
    }
    if has("media") {
        fs::copy(
            m.directory("birlinn-native")?.join("android/Media.kt"),
            kotlin.join("Media.kt"),
        )
        .map_err(io)?;
        host = host.replace("// media: ", "");
    }
    if has("subject-isolation") {
        fs::copy(
            m.directory("birlinn-native")?.join("android/Subject.kt"),
            kotlin.join("Subject.kt"),
        )
        .map_err(io)?;
        host = host.replace("// subject: ", "");
    }
    if has("push") {
        fs::copy(
            m.directory("birlinn-native")?
                .join("android/PushService.kt"),
            kotlin.join("PushService.kt"),
        )
        .map_err(io)?;
        host = host
            .replace("// push: ", "")
            .replace("/* PUSH */", include_str!("../android/push.kt"));
    }
    if has("review") {
        host = host
            .replace("// review: ", "")
            .replace("/* REVIEW */", include_str!("../android/review.kt"));
    }
    if !p.redirects.is_empty() {
        fs::write(
            kotlin.join("Redirect.kt"),
            include_str!("../android/Redirect.kt"),
        )
        .map_err(io)?;
    }
    fs::write(kotlin.join("Activity.kt"), host).map_err(io)
}

/// Lets a TV, which has no touchscreen, install the app.
const TV_FEATURES: &str = r#"<uses-feature android:name="android.software.leanback" android:required="false" /><uses-feature android:name="android.hardware.touchscreen" android:required="false" />"#;
const TV_BANNER: &str = r#" android:banner="@drawable/birlinn_banner""#;
const TV_LAUNCHER: &str = r#"<intent-filter><action android:name="android.intent.action.MAIN" /><category android:name="android.intent.category.LEANBACK_LAUNCHER" /></intent-filter>"#;

/// Tells Rune's activity to show video on its own layer.
const VIDEO_LAYER: &str =
    r#"<meta-data android:name="dev.rune.video_layer" android:value="true" />"#;

fn launcher(tv: bool) -> String {
    if tv {
        format!("{LAUNCHER}{TV_LAUNCHER}")
    } else {
        LAUNCHER.to_owned()
    }
}

const LAUNCHER: &str = r#"<intent-filter><action android:name="android.intent.action.MAIN" /><category android:name="android.intent.category.LAUNCHER" /></intent-filter>"#;

/// The id of the app's own icon among its launcher icons.
pub const DEFAULT_ICON: &str = "default";

/// Stages the notification icon as `birlinn_notification`, in place of any staged before, which
/// the media notification and, with push, Firebase's own notifications show in the status bar,
/// and gives the meta-data naming it to Firebase.
fn notification_icon(icon: Option<&Path>, res: &Path) -> Result<String> {
    for folder in ["drawable", "drawable-nodpi"] {
        for ext in ["xml", "png", "webp"] {
            let old = res.join(folder).join(format!("birlinn_notification.{ext}"));
            if old.exists() {
                fs::remove_file(old).map_err(io)?;
            }
        }
    }
    let Some(icon) = icon else {
        return Ok(String::new());
    };
    let folder = match icon.extension().and_then(|e| e.to_str()) {
        Some("xml") => "drawable",
        Some("png" | "webp") => "drawable-nodpi",
        _ => {
            return Err(format!(
                "android.notification_icon {} must be a vector drawable (.xml), .png or .webp",
                icon.display()
            ));
        }
    };
    let dir = res.join(folder);
    fs::create_dir_all(&dir).map_err(io)?;
    let name = format!(
        "birlinn_notification.{}",
        icon.extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
    );
    fs::copy(icon, dir.join(name))
        .map_err(|e| format!("android.notification_icon {} ({e})", icon.display()))?;
    Ok(r#"<meta-data android:name="com.google.firebase.messaging.default_notification_icon" android:resource="@drawable/birlinn_notification" />"#.to_owned())
}

/// Copies each icon's adaptive layers from `dir/<id>/` (`foreground` and `background`, and
/// optionally `monochrome`, each PNG or WebP) into `res`, and gives every id, the app's own icon
/// first.
fn launcher_icons(dir: &Path, res: &Path) -> Result<Vec<String>> {
    let read = |e: std::io::Error| format!("android.icons {} ({e})", dir.display());
    let mut ids = vec![];
    for entry in fs::read_dir(dir).map_err(read)? {
        let entry = entry.map_err(read)?;
        if entry.file_type().map_err(read)?.is_dir() {
            ids.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    ids.sort();
    let layers = res.join("drawable-nodpi");
    let mipmap = res.join("mipmap");
    for folder in [&layers, &mipmap] {
        fs::create_dir_all(folder).map_err(io)?;
        for old in fs::read_dir(folder).map_err(io)? {
            let old = old.map_err(io)?;
            if old
                .file_name()
                .to_string_lossy()
                .starts_with("birlinn_icon_")
            {
                fs::remove_file(old.path()).map_err(io)?;
            }
        }
    }
    for id in &ids {
        if !icon_id(id) {
            return Err(format!(
                "android.icons: {id:?} must be lowercase letters, digits and _, and not {DEFAULT_ICON}"
            ));
        }
        let mut xml = String::from(
            r#"<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">"#,
        );
        for (layer, required) in [
            ("background", true),
            ("foreground", true),
            ("monochrome", false),
        ] {
            let found = ["png", "webp"]
                .into_iter()
                .map(|ext| (ext, dir.join(id).join(format!("{layer}.{ext}"))))
                .find(|(_, path)| path.is_file());
            match found {
                Some((ext, path)) => {
                    let name = format!("birlinn_icon_{id}_{layer}");
                    fs::copy(&path, layers.join(format!("{name}.{ext}"))).map_err(io)?;
                    xml += &format!(r#"<{layer} android:drawable="@drawable/{name}" />"#);
                }
                None if required => {
                    return Err(format!(
                        "android.icons: {id} has no {layer}.png or {layer}.webp"
                    ));
                }
                None => {}
            }
        }
        xml += "</adaptive-icon>";
        fs::write(mipmap.join(format!("birlinn_icon_{id}.xml")), xml).map_err(io)?;
    }
    ids.insert(0, DEFAULT_ICON.to_owned());
    Ok(ids)
}

pub fn icon_id(id: &str) -> bool {
    id != DEFAULT_ICON
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Rune's `RuneActivity` reads the library to load from the meta-data of the component that
/// started it, which for a launcher entry is the alias, not `BirlinnActivity`.
const ALIAS_LIB: &str = r#"<meta-data android:name="dev.rune.lib_name" android:value="{{lib}}" />"#;

/// A launcher entry for each icon, which the host switches between: the app's own icon enabled,
/// the rest disabled.
fn icon_aliases(ids: &[String]) -> String {
    ids.iter()
        .map(|id| {
            let (enabled, icon) = if id == DEFAULT_ICON {
                ("true", "@drawable/birlinn".to_owned())
            } else {
                ("false", format!("@mipmap/birlinn_icon_{id}"))
            };
            format!(
                r#"<activity-alias android:name=".AppIcon_{id}" android:enabled="{enabled}" android:exported="true" android:icon="{icon}" android:targetActivity=".BirlinnActivity">{ALIAS_LIB}{LAUNCHER}</activity-alias>"#
            )
        })
        .collect()
}

/// The string resources Google's gradle plugin would make from google-services.json, for the
/// Android client whose package is `id`; Firebase starts from them. The plugin takes the
/// client's first API key; `key`, counted from 0, picks another, for a project whose first key
/// may not call Firebase Installations.
fn firebase_values(json: &str, id: &str, key: usize) -> Result<String> {
    let doc: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("google-services.json: {e}"))?;
    let client = doc["client"]
        .as_array()
        .and_then(|clients| {
            clients.iter().find(|c| {
                c["client_info"]["android_client_info"]["package_name"].as_str() == Some(id)
            })
        })
        .ok_or_else(|| format!("google-services.json has no Android client for {id}"))?;
    let api_key = client["api_key"][key]["current_key"]
        .as_str()
        .ok_or_else(|| format!("google-services.json's client for {id} has no API key {key}"))?;
    let required = [
        (
            "google_app_id",
            client["client_info"]["mobilesdk_app_id"].as_str(),
        ),
        (
            "gcm_defaultSenderId",
            doc["project_info"]["project_number"].as_str(),
        ),
        ("google_api_key", Some(api_key)),
        ("google_crash_reporting_api_key", Some(api_key)),
        ("project_id", doc["project_info"]["project_id"].as_str()),
    ];
    let bucket = doc["project_info"]["storage_bucket"].as_str();
    let mut xml = String::from("<resources>");
    for value in required
        .into_iter()
        .map(|(name, value)| value.map(|v| (name, v)).ok_or(name))
        .chain(bucket.map(|v| Ok(("google_storage_bucket", v))))
    {
        let (name, value) = value.map_err(|name| format!("google-services.json has no {name}"))?;
        xml += &format!(
            r#"<string name="{name}" translatable="false">{}</string>"#,
            crate::escape(value)
        );
    }
    Ok(xml + "</resources>")
}

pub fn check(p: &Project) -> Result<()> {
    let abi = p.opt.abi.as_deref().unwrap_or("arm64-v8a");
    tools::target(triple(abi)?)?;
    rust_lib(p, &Android::find()?, abi, "check").map(|_| ())
}

fn rust_lib(p: &Project, sdk: &Android, abi: &str, verb: &str) -> Result<PathBuf> {
    let t = triple(abi)?;
    let host = if cfg!(target_os = "macos") {
        "darwin"
    } else {
        env::consts::OS
    };
    let tools = sdk
        .ndk
        .join(format!("toolchains/llvm/prebuilt/{host}-x86_64/bin"));
    let clang = tools.join(clang(t, p.min_sdk));
    let ar = tools.join(format!("llvm-ar{}", env::consts::EXE_SUFFIX));
    let key = t.replace('-', "_");
    let upper = key.to_uppercase();
    checked(
        p.cargo(verb, Some(t))
            .args([
                "--lib",
                "--config",
                "profile.dev.package.wgpu-types.debug-assertions=false",
            ])
            .env(format!("CC_{key}"), &clang)
            .env(format!("AR_{key}"), ar)
            .env(format!("CARGO_TARGET_{upper}_LINKER"), &clang)
            .env(
                format!("CARGO_TARGET_{upper}_RUSTFLAGS"),
                "-C link-arg=-Wl,-z,max-page-size=16384",
            ),
    )?;
    Ok(tools)
}

fn compile(p: &Project, sdk: &Android, abi: &str, stage: &Path) -> Result<()> {
    let t = triple(abi)?;
    let tools = rust_lib(p, sdk, abi, "build")?;
    let lib = format!("lib{}.so", p.lib);
    let dest = stage.join("lib").join(abi);
    fs::create_dir_all(&dest).map_err(io)?;
    checked(
        sdk.command(&tools.join(format!("llvm-strip{}", env::consts::EXE_SUFFIX)))
            .arg("--strip-unneeded")
            .arg("-o")
            .arg(dest.join(&lib))
            .arg(p.target.join(t).join(p.profile()).join(lib)),
    )
}

/// Names the generated build folder by every feature that changes generated native sources.
fn variant(features: &[String]) -> String {
    let variant = PERMISSIONS
        .iter()
        .map(|(f, _)| *f)
        .chain([
            "sharing",
            "push",
            "android-context",
            "web",
            "app-icons",
            "media",
            "subject-isolation",
            "review",
        ])
        .filter(|s| features.iter().any(|f| f == s))
        .collect::<Vec<_>>()
        .join("-");
    if variant.is_empty() {
        "base".into()
    } else {
        variant
    }
}

/// Refuses providers whose Android code would crash on Fire OS 5 and 6.
fn runs_on(min_sdk: u32, features: &[String]) -> Result<()> {
    const PHONE: [&str; 7] = [
        "app-icons",
        "biometrics",
        "camera",
        "contacts",
        "location",
        "push",
        "subject-isolation",
    ];
    match features.iter().find(|f| PHONE.contains(&f.as_str())) {
        Some(feature) if min_sdk < crate::project::PHONE_MIN_SDK => Err(format!(
            "birlinn-native's {feature} needs android.min_sdk 26 or later"
        )),
        _ => Ok(()),
    }
}

/// The number Android compares to tell an update from the installed app: 1.2.3 is 1002003.
fn version_code(version: &str) -> Result<u32> {
    let core = version.split(['-', '+']).next().unwrap_or_default();
    let parts: Vec<u32> = core.split('.').map_while(|n| n.parse().ok()).collect();
    match parts[..] {
        [major @ 0..=2099, minor @ 0..=999, patch @ 0..=999] => {
            Ok((major * 1_000_000 + minor * 1_000 + patch).max(1))
        }
        _ => Err(format!(
            "version {version}: Android needs major.minor.patch, at most 2099.999.999"
        )),
    }
}

fn assemble(p: &Project, abi: &str) -> Result<PathBuf> {
    let sdk = Android::find()?;
    let t = triple(abi)?;
    tools::target(t)?;
    let m = p.metadata(t)?;
    let features = m.features("birlinn-native");
    runs_on(p.min_sdk, &features)?;
    let mode = if p.opt.production || p.opt.release {
        "release"
    } else {
        "debug"
    };
    let stage_profile = if p.opt.compact { p.profile() } else { mode };
    // Keep each set of generated native sources isolated, including a return to no features.
    let stage = p
        .target
        .join("birlinn/android")
        .join(&p.id)
        .join(format!("{abi}-{stage_profile}-{}", variant(&features)));
    fs::create_dir_all(&stage).map_err(io)?;
    generate(p, &m, &stage, &features)?;
    compile(p, &sdk, abi, &stage)?;
    let mut gradle = sdk.command(&sdk.gradle);
    gradle
        .arg("-p")
        .arg(&stage)
        .arg(format!("-PabiName={abi}"))
        .arg(format!("-PappId={}", p.id))
        .arg(format!("-PminSdk={}", p.min_sdk))
        .arg(format!("-PappVersion={}", p.version))
        .arg(format!("-PappVersionCode={}", version_code(&p.version)?))
        .arg(format!(
            "-PruneSource={}",
            m.directory("rune")?.join("android/src/main/java").display()
        ));
    if p.opt.release && !p.opt.production {
        gradle.arg("-Ppreview=true");
    }
    checked(gradle.arg(if mode == "release" {
        "assembleRelease"
    } else {
        "assembleDebug"
    }))?;
    let apk = fs::read_dir(stage.join("build/outputs/apk").join(mode))
        .map_err(io)?
        .flatten()
        .map(|e| e.path())
        .find(|path| path.extension().is_some_and(|s| s == "apk"))
        .ok_or("Gradle did not produce an APK")?;
    let aapt = sdk.build.join(format!("aapt{}", env::consts::EXE_SUFFIX));
    let report = output(sdk.command(&aapt).args(["dump", "permissions"]).arg(&apk))?;
    let actual: BTreeSet<String> = report
        .lines()
        .filter(|s| s.trim().starts_with("uses-permission"))
        .filter_map(|s| Some(s.split_once("name='")?.1.split_once('\'')?.0.to_owned()))
        .collect();
    let expected = merged(&features, p.internet, &p.id);
    if actual != expected {
        return Err(format!(
            "unexpected merged permissions {actual:?}, expected {expected:?}"
        ));
    }
    if !p.opt.production {
        checked(
            sdk.command(&sdk.build.join(if cfg!(windows) {
                "apksigner.bat"
            } else {
                "apksigner"
            }))
            .arg("verify")
            .arg(&apk),
        )?;
    } else {
        println!("Unsigned production APK. Sign before installing.");
    }
    let dest = stage.join("app.apk");
    fs::copy(apk, &dest).map_err(io)?;
    println!("{}", dest.display());
    Ok(dest)
}
pub fn build(p: &Project, launch: bool) -> Result<()> {
    if launch && p.opt.production {
        return Err(
            "production APKs require signing. Use build android --production --release".into(),
        );
    }
    let serial = launch.then(|| tools::android_device(&p.opt)).transpose()?;
    let abi = match (&p.opt.abi, &serial) {
        (Some(abi), _) => abi.clone(),
        (None, Some(id)) => {
            tools::adb_text(on(id)?.args(["shell", "getprop", "ro.product.cpu.abi"]))?
                .trim()
                .into()
        }
        _ => "arm64-v8a".into(),
    };
    let apk = assemble(p, &abi)?;
    if let Some(id) = serial {
        let installed = tools::adb_text(on(&id)?.args(["install", "-r"]).arg(apk))?;
        if !installed.contains("Success") {
            return Err(installed);
        }
        let start = tools::adb_text(on(&id)?.args([
            "shell",
            "am",
            "start",
            "-S",
            "-W",
            "-n",
            &format!("{}/dev.birlinn.host.BirlinnActivity", p.id),
        ]))?;
        if !start.contains("Status: ok") {
            return Err(start);
        }
        wait_for_activity(&id, &p.id)?;
        println!("Launched {} on {id}", p.id);
    }
    Ok(())
}
// The package-update splash can receive the initial launch intent on Android.
// Wait for the requested host itself, even if am start already reported success.
fn resumed(report: &str, package: &str) -> bool {
    let component = format!("{package}/dev.birlinn.host.BirlinnActivity");
    report.lines().any(|line| {
        let Some((kind, record)) = line.split_once("ActivityRecord{") else {
            return false;
        };
        matches!(
            kind.trim().trim_end_matches([':', '=']).trim(),
            "topResumedActivity" | "mResumedActivity" | "Resumed" | "ResumedActivity"
        ) && record
            .split_ascii_whitespace()
            .any(|word| word == component)
    })
}

fn wait_for_activity(id: &str, package: &str) -> Result<()> {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    loop {
        let report = tools::adb_text(on(id)?.args([
            "shell",
            "dumpsys activity activities | grep -i resumed || true",
        ]))?;
        if resumed(&report, package) {
            return Ok(());
        }
        if start.elapsed() > Duration::from_secs(15) {
            return Err(format!(
                "{package} did not reach the foreground on {id}. Check the device screen and app logs"
            ));
        }
        std::thread::sleep(Duration::from_millis(400));
    }
}

fn hierarchy(output: &str) -> Result<String> {
    let (_, body) = output
        .split_once("<hierarchy")
        .ok_or("Android did not return a UI hierarchy")?;
    let (body, _) = body
        .split_once("</hierarchy>")
        .ok_or("incomplete UI hierarchy")?;
    Ok(format!("<hierarchy{body}</hierarchy>"))
}

fn has_labels(xml: &str) -> bool {
    [r#"text=""#, r#"content-desc=""#]
        .iter()
        .any(|key| xml.split(key).skip(1).any(|value| !value.starts_with('"')))
}

pub fn diagnostics(cmd: &str, p: &Project, path: Option<&str>) -> Result<()> {
    let id = tools::android_device(&p.opt)?;
    match cmd {
        "logs" => {
            let pid = tools::adb_text(on(&id)?.args(["shell", "pidof", "-s", &p.id]))?;
            checked(on(&id)?.args(["logcat", "--pid", pid.trim()]))
        }
        "inspect" => {
            let read = || {
                hierarchy(&tools::adb_text(on(&id)?.args([
                    "exec-out",
                    "uiautomator",
                    "dump",
                    "/dev/stdout",
                ]))?)
            };
            let mut xml = read()?;
            // On a cold launch accessibility can initially expose only the empty host.
            if !has_labels(&xml) {
                std::thread::sleep(std::time::Duration::from_millis(350));
                xml = read()?;
            }
            fs::write(path.unwrap(), xml).map_err(io)
        }
        "snap" => {
            let out = tools::adb_bytes(on(&id)?.args(["exec-out", "screencap", "-p"]))?;
            if !out.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Err("Android screenshot failed".into());
            }
            fs::write(path.unwrap(), out).map_err(io)
        }
        _ => Err("use birlinn inspect tree.json for a portable Rune UI tree".into()),
    }
}

/// An intent filter per scheme, so a link on it opens the activity, which
/// hands it to the app (`RuneActivity`, Rune's `on_open_url`).
fn url_filters(schemes: &[String]) -> String {
    schemes
        .iter()
        .map(|scheme| {
            format!(
                r#"<intent-filter><action android:name="android.intent.action.VIEW" /><category android:name="android.intent.category.DEFAULT" /><category android:name="android.intent.category.BROWSABLE" /><data android:scheme="{scheme}" /></intent-filter>"#
            )
        })
        .collect()
}

/// The activity a browser tab's sign-in redirects to (`Redirect.kt`), one filter for every
/// `scheme://host`, so only those come back to it.
fn redirect_activity(redirects: &[(String, String)]) -> String {
    if redirects.is_empty() {
        return String::new();
    }
    let data: String = redirects
        .iter()
        .map(|(scheme, host)| {
            format!(r#"<data android:scheme="{scheme}" android:host="{host}" />"#)
        })
        .collect();
    format!(
        r#"<activity android:name=".BirlinnRedirect" android:exported="true" android:theme="@android:style/Theme.NoDisplay"><intent-filter><action android:name="android.intent.action.VIEW" /><category android:name="android.intent.category.DEFAULT" /><category android:name="android.intent.category.BROWSABLE" />{data}</intent-filter></activity>"#
    )
}

/// The scheme the Auth Tab catches: the redirects' one scheme, or none when they have several.
pub fn auth_scheme(redirects: &[(String, String)]) -> &str {
    match redirects {
        [(scheme, _), rest @ ..] if rest.iter().all(|(s, _)| s == scheme) => scheme,
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_abi_uses_the_compiler_for_the_oldest_supported_android() {
        let exe = if cfg!(windows) { ".cmd" } else { "" };
        for (abi, min_sdk, name) in [
            ("arm64-v8a", 32, "aarch64-linux-android32-clang"),
            ("x86_64", 28, "x86_64-linux-android28-clang"),
            ("armeabi-v7a", 25, "armv7a-linux-androideabi25-clang"),
        ] {
            assert_eq!(clang(triple(abi).unwrap(), min_sdk), format!("{name}{exe}"));
        }
        assert!(triple("x86").is_err());
        assert!(
            include_str!("../android/build.gradle")
                .contains("minSdk providers.gradleProperty('minSdk')")
        );
    }

    #[test]
    fn a_newer_version_has_a_higher_code() {
        let codes = ["0.0.0", "0.1.1", "0.2.0", "1.0.0-beta.1", "2099.999.999"];
        let codes = codes.map(|v| version_code(v).unwrap());
        assert_eq!(codes, [1, 1_001, 2_000, 1_000_000, 2_099_999_999]);
        for bad in ["1.2", "1.2.3.4", "1.1000.0", "2100.0.0", "1.x.0", ""] {
            assert!(version_code(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn only_a_tv_app_joins_the_tv_home_screen() {
        assert_eq!(launcher(false), LAUNCHER);
        let tv = launcher(true);
        assert_eq!(tv.matches("<intent-filter>").count(), 2);
        assert!(tv.contains("category.LAUNCHER") && tv.contains("category.LEANBACK_LAUNCHER"));
        let optional = TV_FEATURES.matches(r#"required="false""#).count();
        assert_eq!(optional, 2);
        let manifest = include_str!("../android/AndroidManifest.xml");
        assert!(manifest.contains(r#"birlinn"{{banner}}"#) && manifest.contains("<!-- VIDEO -->"));
    }

    #[test]
    fn the_auth_tab_catches_the_one_redirect_scheme() {
        let pair = |s: &str, h: &str| (s.to_owned(), h.to_owned());
        assert_eq!(auth_scheme(&[]), "");
        assert_eq!(
            auth_scheme(&[pair("gotdrops", "tidal"), pair("gotdrops", "qobuz")]),
            "gotdrops"
        );
        assert_eq!(auth_scheme(&[pair("a", "x"), pair("b", "x")]), "");
        assert!(include_str!("../android/web.kt").contains("\"{{auth_scheme}}\""));
        let page = include_str!("../../native/android/WebView.kt");
        for native in ["fun link(url: String)", "fun closed()"] {
            assert!(page.contains(&format!("@JvmStatic external {native}")));
        }
    }
    #[test]
    fn redirects_come_back_to_their_own_activity() {
        assert_eq!(redirect_activity(&[]), "");
        let activity = redirect_activity(&[
            ("gotdrops".to_owned(), "tidal".to_owned()),
            ("gotdrops".to_owned(), "qobuz".to_owned()),
        ]);
        assert!(
            activity.starts_with(
                r#"<activity android:name=".BirlinnRedirect" android:exported="true""#
            )
        );
        assert_eq!(activity.matches("<intent-filter>").count(), 1);
        assert!(activity.contains(r#"<data android:scheme="gotdrops" android:host="tidal" />"#));
        assert!(activity.contains(r#"<data android:scheme="gotdrops" android:host="qobuz" />"#));
        assert!(include_str!("../android/Redirect.kt").contains("class BirlinnRedirect"));
        let manifest = include_str!("../android/AndroidManifest.xml");
        let application = &manifest
            [manifest.find("<application").unwrap()..manifest.find("</application>").unwrap()];
        assert!(application.contains("<!-- REDIRECTS -->"));
    }
    #[test]
    fn a_filter_per_url_scheme() {
        assert_eq!(url_filters(&[]), "");
        let filters = url_filters(&["drops-rust".to_owned(), "x".to_owned()]);
        assert_eq!(filters.matches("<intent-filter>").count(), 2);
        assert!(filters.contains(r#"<data android:scheme="drops-rust" />"#));
        for needed in [
            "android.intent.action.VIEW",
            "android.intent.category.DEFAULT",
            "android.intent.category.BROWSABLE",
        ] {
            assert_eq!(filters.matches(needed).count(), 2, "{needed}");
        }
        let manifest = include_str!("../android/AndroidManifest.xml");
        let activity =
            &manifest[manifest.find("<activity").unwrap()..manifest.find("</activity>").unwrap()];
        assert!(
            activity.contains("<!-- SCHEMES -->"),
            "the filters go in the activity"
        );
    }
    #[test]
    fn rune_can_share_files() {
        let manifest = include_str!("../android/AndroidManifest.xml");
        let application = &manifest
            [manifest.find("<application").unwrap()..manifest.find("</application>").unwrap()];
        assert!(application.contains(
            r#"<provider android:name="dev.rune.RuneShareProvider" android:authorities="${applicationId}.rune.share""#
        ));
        assert!(
            application.contains(r#"android:exported="false" android:grantUriPermissions="true""#)
        );
    }
    #[test]
    fn verifies_the_exact_resumed_host() {
        let app = "dev.birlinn.lab.dev";
        let good = "topResumedActivity=ActivityRecord{123 u0 dev.birlinn.lab.dev/dev.birlinn.host.BirlinnActivity t42}";
        assert!(resumed(good, app));
        assert!(resumed(
            &good.replace("topResumedActivity=", "mResumedActivity: "),
            app
        ));
        assert!(!resumed(good, "dev.birlinn.lab"));
        assert!(!resumed(
            &good.replace("topResumedActivity", "lastResumedActivity"),
            app
        ));
        assert!(!resumed(
            "Status: ok\nActivity: com.android.systemui/com.android.wm.shell.packageupdate.PackageUpdateActivity",
            app
        ));
    }
    #[test]
    fn cold_tree_and_labelled_tree() {
        let empty = r#"<hierarchy><node text="" content-desc=""/></hierarchy>"#;
        assert!(!has_labels(empty));
        assert!(has_labels(&empty.replace("desc=\"\"", "desc=\"Go\"")));
        assert!(has_labels(&empty.replace("text=\"\"", "text=\"Go\"")));
        assert_eq!(hierarchy(&format!("prefix{empty}suffix")).unwrap(), empty);
        assert!(hierarchy("<hierarchy>").is_err());
    }
    #[test]
    fn optional_permissions() {
        assert!(permissions(&[], false).is_empty());
        let f = ["files", "photos", "camera", "location", "contacts"].map(str::to_owned);
        assert_eq!(
            permissions(&f, false).into_iter().collect::<Vec<_>>(),
            [
                "android.permission.ACCESS_COARSE_LOCATION",
                "android.permission.CAMERA",
                "android.permission.READ_CONTACTS"
            ]
        );
        assert!(triple("arm32").is_err());
        assert_eq!(
            permissions(&[], true).into_iter().next().unwrap(),
            "android.permission.INTERNET"
        );
    }
    #[test]
    fn firebase_values_come_from_the_apps_own_client() {
        let json = r#"{
            "project_info": {"project_number": "123", "project_id": "demo", "storage_bucket": "demo.appspot.com"},
            "client": [
                {"client_info": {"mobilesdk_app_id": "1:123:android:other", "android_client_info": {"package_name": "dev.other"}},
                 "api_key": [{"current_key": "other-key"}]},
                {"client_info": {"mobilesdk_app_id": "1:123:android:app", "android_client_info": {"package_name": "dev.app"}},
                 "api_key": [{"current_key": "a&b"}, {"current_key": "second"}]}
            ]
        }"#;
        let xml = firebase_values(json, "dev.app", 0).unwrap();
        assert!(xml.contains(
            r#"<string name="google_app_id" translatable="false">1:123:android:app</string>"#
        ));
        assert!(
            xml.contains(r#"<string name="gcm_defaultSenderId" translatable="false">123</string>"#)
        );
        assert!(
            xml.contains(r#"<string name="google_api_key" translatable="false">a&amp;b</string>"#)
        );
        assert!(!xml.contains("other"));
        let second = firebase_values(json, "dev.app", 1).unwrap();
        assert!(
            second
                .contains(r#"<string name="google_api_key" translatable="false">second</string>"#)
        );
        assert!(firebase_values(json, "dev.app", 2).is_err());
        assert!(firebase_values(json, "dev.missing", 0).is_err());
        let bucketless = json.replace(r#", "storage_bucket": "demo.appspot.com""#, "");
        let xml = firebase_values(&bucketless, "dev.app", 0).unwrap();
        assert!(!xml.contains("google_storage_bucket"));
        assert!(xml.contains("project_id"));
    }
    #[test]
    fn push_expects_what_firebase_merges_in() {
        let push = ["push".to_owned()];
        let list = merged(&push, false, "dev.app");
        assert!(list.contains("com.google.android.c2dm.permission.RECEIVE"));
        assert!(list.contains("dev.app.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION"));
        assert!(
            permissions(&push, false).is_empty(),
            "the manifest itself asks for none"
        );
        assert_eq!(merged(&[], true, "dev.app"), permissions(&[], true));
    }
    #[test]
    fn each_icon_is_a_launcher_alias_and_only_the_apps_own_starts_enabled() {
        let aliases = icon_aliases(&["default".to_owned(), "tiger_night".to_owned()]);
        assert_eq!(aliases.matches("<activity-alias ").count(), 2);
        assert_eq!(aliases.matches(LAUNCHER).count(), 2);
        assert_eq!(
            aliases.matches(ALIAS_LIB).count(),
            2,
            "each alias names the library"
        );
        assert!(aliases.contains(
            r#"android:name=".AppIcon_default" android:enabled="true" android:exported="true" android:icon="@drawable/birlinn""#
        ));
        assert!(aliases.contains(
            r#"android:name=".AppIcon_tiger_night" android:enabled="false" android:exported="true" android:icon="@mipmap/birlinn_icon_tiger_night""#
        ));
        let manifest = include_str!("../android/AndroidManifest.xml");
        assert!(manifest.contains("<!-- LAUNCHER -->") && manifest.contains("<!-- ALIASES -->"));
        assert!(!manifest.contains("android.intent.category.LAUNCHER"));
        for good in ["tiger_night", "a1"] {
            assert!(icon_id(good));
        }
        for bad in ["default", "Tiger", "1a", "_a", "a-b", "a.b", ""] {
            assert!(!icon_id(bad), "{bad}");
        }
    }
    #[test]
    fn icon_layers_are_copied_and_a_rebuild_leaves_none_from_before() {
        let root = env::temp_dir().join(format!("birlinn-icons-{}", std::process::id()));
        let (dir, res) = (root.join("icons"), root.join("res"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(dir.join("tiger")).unwrap();
        for layer in ["foreground.png", "background.png", "monochrome.webp"] {
            fs::write(dir.join("tiger").join(layer), layer).unwrap();
        }
        assert_eq!(launcher_icons(&dir, &res).unwrap(), ["default", "tiger"]);
        let xml = fs::read_to_string(res.join("mipmap/birlinn_icon_tiger.xml")).unwrap();
        assert!(xml.contains(
            r#"<background android:drawable="@drawable/birlinn_icon_tiger_background" />"#
        ));
        assert!(xml.contains(
            r#"<monochrome android:drawable="@drawable/birlinn_icon_tiger_monochrome" />"#
        ));
        fs::remove_file(dir.join("tiger/foreground.png")).unwrap();
        fs::write(dir.join("tiger/foreground.webp"), "webp").unwrap();
        fs::remove_file(dir.join("tiger/monochrome.webp")).unwrap();
        launcher_icons(&dir, &res).unwrap();
        let mut layers: Vec<_> = fs::read_dir(res.join("drawable-nodpi"))
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect();
        layers.sort();
        assert_eq!(
            layers,
            [
                "birlinn_icon_tiger_background.png",
                "birlinn_icon_tiger_foreground.webp"
            ]
        );
        fs::remove_file(dir.join("tiger/background.png")).unwrap();
        assert!(
            launcher_icons(&dir, &res).is_err(),
            "a background is needed"
        );
        fs::create_dir_all(dir.join("default")).unwrap();
        assert!(launcher_icons(&dir, &res).is_err());
        fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn the_notification_icon_is_staged_for_the_status_bar_and_firebase() {
        let root = env::temp_dir().join(format!("birlinn-notify-{}", std::process::id()));
        let res = root.join("res");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let (xml, png) = (root.join("stat.xml"), root.join("stat.png"));
        fs::write(&xml, "<vector />").unwrap();
        fs::write(&png, "png").unwrap();
        let named = notification_icon(Some(&xml), &res).unwrap();
        assert!(
            named.contains(
                r#"android:name="com.google.firebase.messaging.default_notification_icon""#
            )
        );
        assert!(named.contains(r#"android:resource="@drawable/birlinn_notification""#));
        assert!(res.join("drawable/birlinn_notification.xml").exists());
        notification_icon(Some(&png), &res).unwrap();
        assert!(
            !res.join("drawable/birlinn_notification.xml").exists(),
            "one icon of that name"
        );
        assert!(res.join("drawable-nodpi/birlinn_notification.png").exists());
        assert_eq!(notification_icon(None, &res).unwrap(), "");
        assert!(!res.join("drawable-nodpi/birlinn_notification.png").exists());
        assert!(notification_icon(Some(&root.join("stat.svg")), &res).is_err());
        assert!(
            include_str!("../../native/android/Media.kt").contains("\"birlinn_notification\""),
            "the media notification looks it up by that name"
        );
        fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn every_source_feature_names_its_build_folder() {
        assert_eq!(variant(&[]), "base");
        let f = [
            "android-context",
            "push",
            "sharing",
            "notifications",
            "web",
            "media",
        ]
        .map(str::to_owned);
        assert_eq!(
            variant(&f),
            "notifications-sharing-push-android-context-web-media"
        );
    }
    #[test]
    fn media_binds_before_the_app_starts() {
        let activity = include_str!("../android/Activity.kt");
        let load = activity
            .find("// media: System.loadLibrary(nativeLibraryName())")
            .unwrap();
        let bind = activity.find("// media: BirlinnMedia.init(this)").unwrap();
        assert!(load < bind, "bind is native, so the library loads first");
        assert!(bind < activity.find("super.onCreate").unwrap());
        let media = include_str!("../../native/android/Media.kt");
        for native in [
            "fun bind()",
            "fun focusChanged(change: Int)",
            "fun noisy()",
            "fun command(command: Int, positionMs: Long)",
        ] {
            assert!(
                media.contains(&format!("@JvmStatic external {native}")),
                "{native}"
            );
        }
    }
    #[test]
    fn contacts_answer_from_the_start_and_the_page_and_controls_go_with_the_activity() {
        let activity = include_str!("../android/Activity.kt");
        let load = activity
            .find("// contacts: System.loadLibrary(nativeLibraryName())")
            .unwrap();
        let bind = activity.find("// contacts: bindHost(false)").unwrap();
        assert!(load < bind && bind < activity.find("super.onCreate").unwrap());
        let destroyed = activity.find("override fun onDestroy()").unwrap();
        let ended = destroyed + activity[destroyed..].find("super.onDestroy()").unwrap();
        for (hook, source) in [
            (
                "// web: BirlinnWeb.gone(this)",
                include_str!("../../native/android/WebView.kt"),
            ),
            (
                "// media: BirlinnMedia.gone(this)",
                include_str!("../../native/android/Media.kt"),
            ),
        ] {
            assert!(activity[destroyed..ended].contains(hook), "{hook}");
            assert!(source.contains("fun gone(activity: Activity)"), "{hook}");
        }
        assert!(
            include_str!("../android/AndroidManifest.xml").contains("|fontScale|"),
            "Rune takes a new font size without the activity being created again"
        );
    }
    #[test]
    fn subject_isolation_binds_before_the_app_starts_and_links_ml_kit() {
        let activity = include_str!("../android/Activity.kt");
        let load = activity
            .find("// subject: System.loadLibrary(nativeLibraryName())")
            .unwrap();
        let bind = activity
            .find("// subject: BirlinnSubject.init(this)")
            .unwrap();
        assert!(load < bind && bind < activity.find("super.onCreate").unwrap());
        let subject = include_str!("../../native/android/Subject.kt");
        assert!(subject.contains("@JvmStatic external fun bind()"));
        for called in [
            "fun available(): Boolean",
            "fun isolate(encoded: ByteArray): ByteArray",
        ] {
            assert!(subject.contains(called), "{called}");
        }
        assert!(include_str!("../android/build.gradle").contains(
            "// subject: dependencies { implementation 'com.google.android.gms:play-services-mlkit-subject-segmentation:"
        ));
    }
    #[test]
    fn push_asks_for_notifications_and_review_links_play_review() {
        let activity = include_str!("../android/Activity.kt");
        for hook in [
            "// push: private external fun pushAnswered()",
            "// push: pushResumed()",
            "// push: if (code == pushRequest) pushResult()",
            "/* PUSH */",
            "/* REVIEW */",
        ] {
            assert!(activity.contains(hook), "{hook}");
        }
        let push = include_str!("../android/push.kt");
        for called in [
            "fun pushPermission(): String",
            "fun requestPush(): Boolean",
            "fun openPushSettings(): Boolean",
        ] {
            assert!(push.contains(called), "{called}");
        }
        let review = include_str!("../android/review.kt");
        for called in [
            "fun reviewAvailable(): Boolean",
            "fun requestReview(): Boolean",
        ] {
            assert!(review.contains(called), "{called}");
        }
        assert!(
            include_str!("../android/build.gradle").contains(
                "// review: dependencies { implementation 'com.google.android.play:review:"
            )
        );
        assert!(include_str!("../android/AndroidManifest.xml").contains("<!-- QUERIES -->"));
    }
}

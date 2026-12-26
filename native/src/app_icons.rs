//! The launcher icon: which of the app's icons the launcher shows, a switch to another, and the
//! shape the launcher gives icons. On Android each icon is a launcher entry the CLI declares from
//! `icons` in `[android]`, on iOS an alternate icon from `icons` in `[ios]`; elsewhere there is no
//! icon to read and a switch answers an error.

#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
use ios::{current, set};

/// The id of the app's own icon.
pub const DEFAULT_APP_ICON: &str = "default";

/// The id of the icon the launcher shows, or of the one chosen to replace it when the app next
/// leaves the screen. `None` where the icon can't be switched, or no activity is shown; on iOS an
/// iPad running an iPhone app can't.
#[must_use]
pub fn app_icon() -> Option<String> {
    current()
}

/// Chooses the launcher icon by id. Android switches it when the app next leaves the screen, as
/// switching closes the app's task; iOS switches it now and says so in an alert of its own.
/// [`app_icon`] reads the choice at once. An error for an id the app doesn't have, and where the
/// icon can't be switched.
pub fn app_icon_set(id: &str) -> Result<(), &'static str> {
    set(id)
}

/// The outline the launcher cuts every icon to (a circle on Pixel, a rounded square on Samsung),
/// as points on a 100 by 100 canvas; `None` where unknown. A launcher that draws its own shape
/// over the device's is not reflected. iOS doesn't say.
#[must_use]
pub fn app_icon_mask() -> Option<Vec<[f32; 2]>> {
    mask().as_deref().and_then(parse)
}

fn parse(points: &str) -> Option<Vec<[f32; 2]>> {
    let numbers = points
        .split_ascii_whitespace()
        .map(str::parse::<f32>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let (points, rest) = numbers.as_chunks::<2>();
    (points.len() >= 3 && rest.is_empty()).then(|| points.to_vec())
}

#[cfg(target_os = "android")]
fn current() -> Option<String> {
    crate::host::call_string("appIcon", "()Ljava/lang/String;", &[])
}

#[cfg(target_os = "android")]
fn set(id: &str) -> Result<(), &'static str> {
    if crate::host::call("setAppIcon", "(Ljava/lang/String;)Z", &[id]) {
        Ok(())
    } else {
        Err("could not switch the icon")
    }
}

#[cfg(target_os = "android")]
fn mask() -> Option<String> {
    crate::host::call_string("appIconMask", "()Ljava/lang/String;", &[])
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn current() -> Option<String> {
    None
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn set(_: &str) -> Result<(), &'static str> {
    Err("unsupported")
}

#[cfg(not(target_os = "android"))]
fn mask() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mask_reads_as_points_or_not_at_all() {
        assert_eq!(
            parse("50 0 100 50 50 100 0 50"),
            Some(vec![[50., 0.], [100., 50.], [50., 100.], [0., 50.]])
        );
        for bad in ["", "1 2 3 4", "1 2 3 4 5", "1 2 3 x 5 6"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert_eq!(app_icon(), None);
        assert!(app_icon_set(DEFAULT_APP_ICON).is_err());
        assert_eq!(app_icon_mask(), None);
    }
}

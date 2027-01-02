//! The look of the desktop as one value: read, changed with Plasma's own
//! tools, and kept under a name.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use crate::color::{self, Rgb};
use crate::dock::Dock;
use crate::kconfig::{self, read, write};
use crate::state::write_atomic;
use crate::system::run;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tone {
    Light,
    Dark,
    /// Light by day, dark by night.
    Auto,
}

/// Accent colours to choose from. The first one is the theme's own.
pub const ACCENTS: [(Rgb, &str); 10] = [
    (0x146BC0, "Mavi"), (0x0E8A8A, "Turkuaz"), (0x2E7D46, "Yeşil"), (0x8A8F1F, "Zeytin"), (0xC98A12, "Kehribar"),
    (0xD8572A, "Tilki"), (0xC2374B, "Nar"), (0xB0388F, "Fuşya"), (0x7350C4, "Mor"), (0x5B6B7B, "Arduvaz"),
];

pub const LIGHT: &str = "org.foxai.light.desktop";
pub const DARK: &str = "org.foxai.dark.desktop";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// A later version may know more than the one that kept a look.
#[serde(default)]
pub struct Look {
    pub tone: Tone,
    /// None: the colour of the theme.
    pub accent: Option<Rgb>,
    /// None: whatever is there stays.
    pub paper: Option<String>,
    /// Buttons of windows on the left.
    pub left: bool,
    /// Percent of the usual time: 0 for no animations.
    pub motion: u32,
    pub pointer: u32,
    /// Points.
    pub text: u32,
    pub icon: u32,
    pub hide: bool,
    pub everywhere: bool,
}

impl Default for Look {
    fn default() -> Look {
        let dock = Dock::default();
        Look { tone: Tone::Auto, accent: None, paper: None, left: false, motion: 100, pointer: 24, text: 10, icon: dock.icon, hide: dock.hide, everywhere: dock.everywhere }
    }
}

const BUTTONS: &str = "org.kde.kdecoration2";
const FONTS: [(&str, &str, i32); 6] = [
    ("General", "font", 0), ("General", "menuFont", 0), ("General", "toolBarFont", 0),
    ("General", "fixed", 0), ("General", "smallestReadableFont", -2), ("WM", "activeFont", 0),
];

fn number(file: &str, group: &str, key: &str) -> Option<f64> {
    read(file, group, key)?.parse().ok().filter(|n: &f64| n.is_finite())
}

/// "r,g,b" or "#rrggbb", as KDE writes colours.
fn kde_color(text: &str) -> Option<Rgb> {
    color::parse(text).or_else(|| {
        let parts: Vec<u8> = text.split(',').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
        (parts.len() >= 3).then(|| parts[..3].iter().fold(0, |all, p| (all << 8) | u32::from(*p)))
    })
}

/// Ours are FoxAI and FoxAI-Tan.
const OURS: &str = "/usr/share/wallpapers/FoxAI";
const LOCK: &str = "Greeter][Wallpaper][org.kde.image][General";

/// The accent of the desktop. The portal tells that it changed, but of Plasma
/// 6.8 it still names the one before, so its number is only the last resort.
pub fn accent_now(portal: Option<Rgb>) -> Option<Rgb> {
    let of = |group: &str, key: &str| read("kdeglobals", group, key).and_then(|c| kde_color(&c));
    of("General", "AccentColor").or_else(|| of("Colors:Selection", "BackgroundNormal")).or(portal)
}

/// When the automatic theme changes, in words.
pub fn hours() -> String {
    if read("knighttimerc", "General", "Source").as_deref() != Some("Times") {
        return "Güneş batınca koyuya, doğunca açığa döner. Bunun için bilgisayarın yeri internetten sorulabilir".into();
    }
    let at = |key: &str, usual: &str| {
        let time = read("knighttimerc", "Times", key).unwrap_or_default();
        time.get(..5).filter(|t| t.is_ascii() && t.as_bytes()[2] == b':').unwrap_or(usual).to_string()
    };
    format!("Koyuya geçiş {}, açığa geçiş {}", at("SunsetStart", "18:00"), at("SunriseStart", "06:00"))
}

impl Look {
    pub fn now() -> Look {
        let auto = read("kdeglobals", "KDE", "AutomaticLookAndFeel").as_deref() == Some("true");
        let scheme = read("kdeglobals", "General", "ColorScheme").unwrap_or_default();
        let font = read("kdeglobals", "General", "font").unwrap_or_default();
        let dock = Dock::load();
        Look {
            tone: if auto { Tone::Auto } else if scheme.ends_with("Dark") { Tone::Dark } else { Tone::Light },
            accent: read("kdeglobals", "General", "AccentColor").and_then(|c| kde_color(&c)),
            paper: kconfig::wallpaper(),
            left: read("kwinrc", BUTTONS, "ButtonsOnLeft").is_some_and(|b| b.contains('X')),
            motion: number("kdeglobals", "KDE", "AnimationDurationFactor").map_or(100, |f| (f * 100.0).round().clamp(0.0, 400.0) as u32),
            pointer: number("kcminputrc", "Mouse", "cursorSize").map_or(24, |s| s.clamp(8.0, 256.0) as u32),
            text: font.split(',').nth(1).and_then(|s| s.parse().ok()).unwrap_or(10),
            icon: dock.icon,
            hide: dock.hide,
            everywhere: dock.everywhere,
        }
    }

    /// Brings the desktop from `old` to this; what is the same stays untouched.
    pub fn apply(&self, old: &Look) -> Result<()> {
        if self.tone != old.tone {
            tone(self.tone).context("Tema değiştirilemedi")?;
        }
        // A theme brings its own colours along.
        if self.accent != old.accent || (self.tone != old.tone && self.accent.is_some()) {
            accent(self.accent).context("Renk değiştirilemedi")?;
        }
        if let Some(paper) = self.paper.as_ref().filter(|p| old.paper.as_ref() != Some(p)) {
            run("plasma-apply-wallpaperimage", &[paper]).context("Duvar kâğıdı değiştirilemedi")?;
            // The lock screen goes along, unless it has a picture of its own.
            let locked = read("kscreenlockerrc", LOCK, "Image").unwrap_or_default();
            let locked = locked.trim_start_matches("file://").trim_end_matches('/');
            let before = old.paper.as_deref().unwrap_or_default().trim_end_matches('/');
            if locked.is_empty() || locked == before || locked.starts_with(OURS) {
                write("kscreenlockerrc", LOCK, "Image", Some(&format!("file://{paper}")))?;
            }
        }
        if self.left != old.left {
            let (left, right) = if self.left { (Some("XIA"), Some("M")) } else { (None, None) };
            write("kwinrc", BUTTONS, "ButtonsOnLeft", left)?;
            write("kwinrc", BUTTONS, "ButtonsOnRight", right)?;
            tell("org.kde.KWin", "/KWin", "org.kde.KWin", "reconfigure")?;
        }
        if self.motion != old.motion {
            write("kdeglobals", "KDE", "AnimationDurationFactor", Some(&(f64::from(self.motion) / 100.0).to_string()))?;
        }
        if self.pointer != old.pointer {
            // Plasma's own tool leaves the size alone when the theme is the same.
            write("kcminputrc", "Mouse", "cursorSize", Some(&self.pointer.to_string()))?;
            let pointer_changed = (5i32, 0i32);
            zbus::blocking::Connection::session()?
                .emit_signal(None::<&str>, "/KGlobalSettings", "org.kde.KGlobalSettings", "notifyChange", &pointer_changed)
                .context("Kaydedildi, işaretçi bir sonraki oturumda değişir")?;
        }
        if self.text != old.text {
            text(self.text)?;
        }
        if (self.icon, self.hide, self.everywhere) != (old.icon, old.hide, old.everywhere) {
            Dock { icon: self.icon, hide: self.hide, everywhere: self.everywhere, ..Dock::load() }.save()?;
            tell("org.foxai.Shell", "/org/foxai/Shell", "org.foxai.Shell1", "Reload").context("Kaydedildi, dock çalışmıyor")?;
        }
        Ok(())
    }
}

fn tone(tone: Tone) -> Result<()> {
    write("kdeglobals", "KDE", "DefaultLightLookAndFeel", Some(LIGHT))?;
    write("kdeglobals", "KDE", "DefaultDarkLookAndFeel", Some(DARK))?;
    let auto = tone == Tone::Auto;
    write("kdeglobals", "KDE", "AutomaticLookAndFeel", Some(if auto { "true" } else { "false" }))?;
    if !auto {
        run("plasma-apply-lookandfeel", &["-a", if tone == Tone::Dark { DARK } else { LIGHT }])?;
    }
    Ok(())
}

fn accent(accent: Option<Rgb>) -> Result<()> {
    match accent {
        Some(c) => {
            write("kdeglobals", "General", "accentColorFromWallpaper", Some("false"))?;
            // The tool only colours the scheme. Without this, System Settings
            // and we ourselves would still show the old choice.
            let text = format!("{},{},{}", c >> 16 & 0xFF, c >> 8 & 0xFF, c & 0xFF);
            write("kdeglobals", "General", "AccentColor", Some(&text))?;
            run("plasma-apply-colorscheme", &["--accent-color", &format!("#{c:06x}")])?;
        }
        None => {
            write("kdeglobals", "General", "AccentColor", None)?;
            write("kdeglobals", "General", "LastUsedCustomAccentColor", None)?;
            // The tool does nothing when the scheme is already the chosen one.
            let now = read("kdeglobals", "General", "ColorScheme").unwrap_or_else(|| "FoxAILight".into());
            let other = if now == "BreezeLight" { "BreezeDark" } else { "BreezeLight" };
            run("plasma-apply-colorscheme", &[other])?;
            run("plasma-apply-colorscheme", &[&now])?;
        }
    }
    Ok(())
}

/// The family and the weight that the user has stay as they are.
fn resized(font: &str, points: i32) -> String {
    let mut parts: Vec<&str> = font.split(',').collect();
    let size = points.max(6).to_string();
    if parts.len() < 2 {
        return format!("Noto Sans,{size},-1,5,50,0,0,0,0,0");
    }
    parts[1] = &size;
    parts.join(",")
}

fn text(points: u32) -> Result<()> {
    for (group, key, more) in FONTS {
        let first = if key == "fixed" { "Noto Sans Mono,10,-1,5,50,0,0,0,0,0" } else { "" };
        let now = read("kdeglobals", group, key).unwrap_or(first.into());
        write("kdeglobals", group, key, Some(&resized(&now, points as i32 + more)))?;
    }
    let bus = zbus::blocking::Connection::session()?;
    bus.emit_signal(None::<&str>, "/KDEPlatformTheme", "org.kde.KDEPlatformTheme", "refreshFonts", &())?;
    Ok(())
}

fn tell(name: &str, path: &str, interface: &str, method: &str) -> Result<()> {
    zbus::blocking::Connection::session()?.call_method(Some(name), path, Some(interface), method, &())?;
    Ok(())
}

/// Looks with a name, in one file.
pub type Kept = Vec<(String, Look)>;
const MOST: usize = 40;

fn file() -> PathBuf {
    crate::dock::folder().with_file_name("foxai-style.json")
}

/// The looks that can be read, and what to tell when some cannot. Then the
/// whole file is put aside first, because the next `save` writes a new one.
pub fn kept() -> (Kept, Option<String>) {
    kept_in(&file())
}

fn kept_in(file: &Path) -> (Kept, Option<String>) {
    let text = match std::fs::read(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (vec![], None),
        Err(e) => return (vec![], Some(format!("Kayıtlı görünümler okunamadı: {e}"))),
    };
    let all: Vec<serde_json::Value> = serde_json::from_slice(&text).unwrap_or_default();
    let good: Kept = all.iter().filter_map(|v| serde_json::from_value(v.clone()).ok()).collect();
    if good.len() == all.len() && (!all.is_empty() || text.trim_ascii() == b"[]") {
        return (good, None);
    }
    let aside = (1..).map(|n| file.with_extension(format!("okunamadi-{n}"))).find(|p| std::fs::symlink_metadata(p).is_err());
    let told = match aside.map(|to| std::fs::rename(file, &to).and_then(|()| write_all(file, &good)).map(|()| to)) {
        Some(Ok(to)) => format!("Kayıtlı görünümlerin bir bölümü okunamadı. Eski dosya {} olarak saklandı.", to.display()),
        Some(Err(e)) => format!("Kayıtlı görünümler okunamadı ve ayrı saklanamadı: {e}"),
        None => "Kayıtlı görünümler okunamadı".into(),
    };
    (good, Some(told))
}

fn write_all(file: &Path, all: &Kept) -> std::io::Result<()> {
    write_atomic(file, serde_json::to_string_pretty(all)?.as_bytes()).map_err(std::io::Error::other)
}

pub fn keep(all: &mut Kept, name: &str, look: Look) -> Result<()> {
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(40).collect();
    if name.is_empty() {
        bail!("Bir ad yazın");
    }
    all.retain(|(n, _)| *n != name);
    if all.len() >= MOST {
        bail!("En çok {MOST} görünüm saklanır, önce birini silin");
    }
    all.push((name, look));
    save(all)
}

pub fn save(all: &Kept) -> Result<()> {
    Ok(write_all(&file(), all)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_as_kde_writes_them() {
        assert_eq!(kde_color("20,107,192"), Some(0x146BC0));
        assert_eq!(kde_color("20,107,192,255"), Some(0x146BC0));
        assert_eq!(kde_color("#146bc0"), Some(0x146BC0));
        assert_eq!((kde_color("300,0,0"), kde_color("1,2"), kde_color("")), (None, None, None));
    }

    #[test]
    fn kept_looks_are_never_lost() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("foxai-style.json");
        assert_eq!(kept_in(&file), (vec![], None));
        // From an older version: a field is missing.
        std::fs::write(&file, r#"[["Eski",{"tone":"Dark","icon":52}]]"#).unwrap();
        let (looks, told) = kept_in(&file);
        assert_eq!((looks[0].0.as_str(), looks[0].1.icon, looks[0].1.tone, told), ("Eski", 52, Tone::Dark, None));
        // One is damaged: the other stays, and so does the old file.
        let bad = r#"[["A",{"tone":"Dark"}],["B",{"tone":7}]]"#;
        for (n, text, left) in [(1, bad, 1), (2, "{", 0)] {
            std::fs::write(&file, text).unwrap();
            let (looks, told) = kept_in(&file);
            assert!(looks.len() == left && told.is_some());
            assert_eq!(std::fs::read_to_string(dir.path().join(format!("foxai-style.okunamadi-{n}"))).unwrap(), text);
            assert_eq!(kept_in(&file), (looks, None));
        }
    }

    #[test]
    fn a_font_keeps_its_family() {
        assert_eq!(resized("Hack Nerd,10,-1,5,400,0,0", 14), "Hack Nerd,14,-1,5,400,0,0");
        assert!(resized("", 12).starts_with("Noto Sans,12,"));
        assert!(resized("A,10", 3).starts_with("A,6"));
    }
}

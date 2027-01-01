//! KDE's settings: read from the files, the user's first, and written with
//! KDE's own tool, so that System Settings shows the same.

use std::fs;
use std::path::PathBuf;

use anyhow::Result;

use crate::system::run;

fn folders() -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let own = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or(home.join(".config"));
    let system = std::env::var("XDG_CONFIG_DIRS").ok().filter(|d| !d.is_empty()).unwrap_or("/etc/xdg".into());
    std::iter::once(own).chain(system.split(':').map(PathBuf::from)).collect()
}

/// The value in the first file that has one.
pub fn read(file: &str, group: &str, key: &str) -> Option<String> {
    folders().iter().find_map(|f| value(&fs::read_to_string(f.join(file)).ok()?, group, key))
}

fn value(text: &str, group: &str, key: &str) -> Option<String> {
    let head = format!("[{group}]");
    let lines = text.lines().map(str::trim).skip_while(|l| *l != head).skip(1).take_while(|l| !l.starts_with('['));
    // "Key[$d]" marks a deleted value, "Key[$i]" a fixed one.
    lines.filter_map(|l| l.split_once('=')).find_map(|(k, v)| {
        let k = k.trim();
        (k == key || k.strip_prefix(key) == Some("[$i]")).then(|| v.trim().replace("\\s", " "))
    })
}

/// The picture on the desktop, which Plasma keeps for each screen.
pub fn wallpaper() -> Option<String> {
    picture(&fs::read_to_string(folders().first()?.join("plasma-org.kde.plasma.desktop-appletsrc")).ok()?)
}

fn picture(text: &str) -> Option<String> {
    let groups = text.lines().filter_map(|l| l.trim().strip_prefix('[')?.strip_suffix(']'));
    let mut mine = groups.filter(|g| g.starts_with("Containments][") && g.ends_with("][Wallpaper][org.kde.image][General"));
    let found = mine.find_map(|g| value(text, g, "Image"))?;
    Some(found.strip_prefix("file://").map(String::from).unwrap_or(found))
}

/// `None` brings the default back. A group within a group is written as in the
/// file: "Outer][Inner".
pub fn write(file: &str, group: &str, key: &str, value: Option<&str>) -> Result<()> {
    let mut args = vec!["--notify", "--file", file];
    args.extend(group.split("][").flat_map(|g| ["--group", g]));
    args.extend(["--key", key]);
    match value {
        // What begins with a dash is a value here, never an option.
        Some(v) => args.extend(["--", v]),
        None => args.extend(["--delete", "--", ""]),
    }
    run("kwriteconfig6", &args)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_right_group_and_key() {
        let text = "[General]\nfont=Noto Sans,10\nAccentColor[$d]\n\n[KDE]\nSingleClick=false\nfont=x\n[KDE][Sub]\nSingleClick=true\nX[$i]=1\n";
        assert_eq!(value(text, "General", "font").as_deref(), Some("Noto Sans,10"));
        assert_eq!(value(text, "KDE", "SingleClick").as_deref(), Some("false"));
        assert_eq!(value(text, "KDE][Sub", "X").as_deref(), Some("1"));
        assert_eq!(value(text, "General", "AccentColor"), None);
        assert_eq!(value(text, "General", "SingleClick"), None);
        assert_eq!(value("", "a", "b"), None);
    }

    #[test]
    fn finds_the_wallpaper() {
        let text = "[Containments][1]\nplugin=x\n[Containments][27][Wallpaper][org.kde.image][General]\nImage=file:///usr/share/wallpapers/FoxAI/\n";
        assert_eq!(picture(text).as_deref(), Some("/usr/share/wallpapers/FoxAI/"));
        assert_eq!(picture("[Containments][1]\nImage=x\n"), None);
    }
}

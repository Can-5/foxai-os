//! The applications of this computer, from their desktop entries.

use std::collections::{BTreeMap, btree_map::Entry};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct App {
    /// Name of the file without ".desktop"; folders become dashes.
    pub id: String,
    pub name: String,
    pub icon: String,
    pub command: Vec<String>,
    pub terminal: bool,
    pub folder: Option<String>,
    /// What the program itself offers beside opening: name and command.
    pub actions: Vec<(String, Vec<String>)>,
    class: String,
    /// Further words a person may search for.
    words: String,
}

impl App {
    /// A program of our own choice, which no desktop entry describes.
    pub fn own(id: &str, name: &str, command: Vec<String>) -> App {
        App { id: id.into(), name: name.into(), command, ..App::default() }
    }
}

/// Folders with `applications` and `icons`, the most important first.
pub fn data_folders() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let own = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or(home.join(".local/share"));
    let system = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let system = if system.is_empty() { "/usr/local/share:/usr/share".into() } else { system };
    std::iter::once(own).chain(system.split(':').filter(|d| !d.is_empty()).map(PathBuf::from)).collect()
}

/// Applications, and the pages of the system settings, which hide themselves
/// from menus and are only found by searching.
pub fn read_all(folders: &[PathBuf]) -> (Vec<App>, Vec<App>) {
    let language = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|s| !s.is_empty()))
        .unwrap_or_default();
    // The first folder that has a name decides, also when it hides the program.
    let mut found: BTreeMap<String, Option<App>> = BTreeMap::new();
    for folder in folders {
        let base = folder.join("applications");
        let mut open = vec![base.clone()];
        while let Some(dir) = open.pop() {
            for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    open.push(path);
                    continue;
                }
                let Ok(rel) = path.strip_prefix(&base) else { continue };
                let Some(id) = rel.to_str().and_then(|r| r.strip_suffix(".desktop")) else { continue };
                let id = id.replace('/', "-");
                if let Entry::Vacant(free) = found.entry(id) {
                    let app = fs::read_to_string(&path).ok().and_then(|t| parse(free.key(), &t, &language));
                    free.insert(app);
                }
            }
        }
    }
    let mut all: Vec<App> = found.into_values().flatten().collect();
    all.sort_by_cached_key(|a| fold(&a.name));
    all.into_iter().partition(|a| !is_page(&a.id))
}

fn is_page(id: &str) -> bool {
    id.starts_with("kcm_")
}

fn parse(id: &str, text: &str, language: &str) -> Option<App> {
    let fields = group(text, "[Desktop Entry]");
    let get = |k: &str| fields.get(k).copied();
    let yes = |k: &str| get(k) == Some("true");
    let language = language.split('.').next().unwrap_or_default();
    let short = language.split('_').next().unwrap_or_default();
    let pick = |fields: &BTreeMap<&str, &str>, k: &str| {
        let keys = [format!("{k}[{language}]"), format!("{k}[{short}]"), k.to_string()];
        keys.iter().find_map(|k| fields.get(k.as_str())).map(|v| unescape(v))
    };
    let local = |k: &str| pick(&fields, k);
    let lists_kde = |k: &str| get(k).map(|v| v.split(';').any(|d| d == "KDE"));
    if get("Type") != Some("Application")
        || (yes("NoDisplay") && !is_page(id))
        || yes("Hidden")
        || lists_kde("OnlyShowIn") == Some(false)
        || lists_kde("NotShowIn") == Some(true)
        || get("TryExec").is_some_and(|p| !exists(p))
    {
        return None;
    }
    let name = local("Name")?;
    let command = split_exec(&unescape(get("Exec")?), &name)?;
    let words = [local("GenericName"), local("Keywords"), local("Comment"), Some(id.to_string())];
    let actions = get("Actions").unwrap_or_default().split(';').filter(|a| !a.is_empty()).take(MOST_ACTIONS).filter_map(|a| {
        let own = group(text, &format!("[Desktop Action {a}]"));
        let title = pick(&own, "Name")?;
        let command = split_exec(&unescape(own.get("Exec")?), &name)?;
        Some((title, command))
    });
    let actions = actions.collect();
    Some(App {
        id: id.into(),
        actions,
        icon: get("Icon").unwrap_or("application-x-executable").into(),
        command,
        terminal: yes("Terminal"),
        folder: get("Path").filter(|p| !p.is_empty()).map(Into::into),
        class: get("StartupWMClass").unwrap_or_default().to_lowercase(),
        words: fold(&words.into_iter().flatten().collect::<Vec<_>>().join(" ")),
        name,
    })
}

/// More would make the menu longer than it helps.
const MOST_ACTIONS: usize = 6;

/// The lines of one part of a desktop entry.
fn group<'a>(text: &'a str, head: &str) -> BTreeMap<&'a str, &'a str> {
    let lines = text.lines().skip_while(|l| l.trim() != head).skip(1).take_while(|l| !l.starts_with('['));
    lines.filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim(), v.trim())).collect()
}

fn exists(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).exists();
    }
    std::env::var("PATH").unwrap_or_else(|_| "/usr/bin".into()).split(':').any(|d| Path::new(d).join(program).exists())
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n' | 't' | 'r') => out.push(' '),
            Some('\\') => out.push('\\'),
            Some(other) => out.extend(['\\', other]),
            None => out.push('\\'),
        }
    }
    out
}

/// The program and its arguments, as the desktop entry specification says. No
/// shell sees them.
fn split_exec(exec: &str, name: &str) -> Option<Vec<String>> {
    let mut args = Vec::new();
    let mut now = String::new();
    let (mut quoted, mut any) = (false, false);
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            '\\' if quoted => now.extend(chars.next()),
            ' ' | '\t' if !quoted => {
                if any || !now.is_empty() {
                    args.push(std::mem::take(&mut now));
                }
                any = false;
            }
            '%' => match chars.next()? {
                '%' => now.push('%'),
                'c' => now.push_str(name),
                // Files, addresses and old codes: there are none to give.
                _ => {}
            },
            _ => now.push(c),
        }
    }
    if quoted {
        return None;
    }
    if any || !now.is_empty() {
        args.push(now);
    }
    (!args.is_empty()).then_some(args)
}

/// Small letters without the marks that people leave out while searching.
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| {
            Some(match c {
                'ı' | 'î' | 'í' => 'i',
                'ğ' => 'g',
                'ü' | 'û' | 'ú' => 'u',
                'ş' => 's',
                'ö' | 'ó' | 'ô' => 'o',
                'ç' => 'c',
                'â' | 'á' | 'à' | 'ä' => 'a',
                'é' | 'è' | 'ê' => 'e',
                // What small letters make of İ.
                '\u{307}' => return None,
                _ => c,
            })
        })
        .collect()
}

/// Indexes of the applications that fit, the best first.
pub fn search(apps: &[App], text: &str) -> Vec<usize> {
    let text = fold(text.trim());
    if text.is_empty() {
        return (0..apps.len()).collect();
    }
    let mut hits: Vec<(u8, usize)> = apps
        .iter()
        .enumerate()
        .filter_map(|(i, a)| {
            let name = fold(&a.name);
            let rank = match () {
                _ if name.starts_with(&text) => 0,
                _ if name.split([' ', '-']).any(|w| w.starts_with(&text)) => 1,
                _ if name.contains(&text) => 2,
                _ if a.words.split([' ', ';', '.']).any(|w| w.starts_with(&text)) => 3,
                _ if text.contains(' ') && text.split(' ').all(|t| name.contains(t) || a.words.contains(t)) => 4,
                _ => return None,
            };
            Some((rank, i))
        })
        .collect();
    hits.sort();
    hits.into_iter().map(|(_, i)| i).collect()
}

/// The application a window belongs to.
pub fn of_window<'a>(apps: &'a [App], app_id: &str) -> Option<&'a App> {
    let id = app_id.strip_suffix(".desktop").unwrap_or(app_id);
    let id = id.rsplit('/').next().unwrap_or(id);
    let low = id.to_lowercase();
    apps.iter()
        .find(|a| a.id == id)
        .or_else(|| apps.iter().find(|a| a.id.to_lowercase() == low))
        .or_else(|| apps.iter().find(|a| !a.class.is_empty() && a.class == low))
        .or_else(|| apps.iter().find(|a| a.id.rsplit('.').next().is_some_and(|l| l.to_lowercase() == low)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "[Desktop Entry]\nType=Application\nName=Files\nName[tr]=Dosyalar\nKeywords=klasör;\n\
                        Exec=dolphin --new %U\nIcon=dolphin\nStartupWMClass=Dolphin\n\n[Desktop Action x]\nName=No\nExec=no\n";

    fn app(name: &str) -> App {
        parse(&format!("org.x.{name}"), &format!("[Desktop Entry]\nType=Application\nName={name}\nExec=x"), "").unwrap()
    }

    #[test]
    fn reads_the_language_and_only_the_main_group() {
        let a = parse("org.kde.dolphin", FILE, "tr_TR.UTF-8").unwrap();
        assert_eq!(a.name, "Dosyalar");
        assert_eq!(a.command, ["dolphin", "--new"]);
        assert_eq!(parse("x", FILE, "de_DE").unwrap().name, "Files");
        assert_eq!(parse("x", &FILE.replace("Icon=", "NoDisplay=true\nIcon="), ""), None);
        assert_eq!(parse("x", &FILE.replace("Icon=", "OnlyShowIn=GNOME;\nIcon="), ""), None);
        assert_eq!(parse("x", "", ""), None);
    }

    #[test]
    fn actions_of_a_program_are_offered() {
        let text = "[Desktop Entry]\nType=Application\nName=F\nExec=f\nActions=new;gone;bad;\n\n\
                    [Desktop Action new]\nName=New\nName[tr]=Yeni\nExec=f --new %u\n[Desktop Action bad]\nName=Bad\n";
        let a = parse("f", text, "tr_TR").unwrap();
        assert_eq!(a.actions, [("Yeni".to_string(), vec!["f".to_string(), "--new".into()])]);
        assert!(parse("org.kde.dolphin", FILE, "").unwrap().actions.is_empty());
    }

    #[test]
    fn commands_are_split_without_a_shell() {
        let s = |t: &str| split_exec(t, "Ad");
        assert_eq!(s(r#"sh -c "a \"b\" $(id)" %f"#).unwrap(), ["sh", "-c", "a \"b\" $(id)"]);
        assert_eq!(s("x --title=%c 100%%").unwrap(), ["x", "--title=Ad", "100%"]);
        assert_eq!(s("x \"\" y").unwrap(), ["x", "", "y"]);
        assert_eq!(s("x \"open"), None);
        assert_eq!(s("%U"), None);
        assert_eq!(s("x %"), None);
    }

    #[test]
    fn search_forgives_turkish_letters() {
        let apps = [app("Sistem Ayarları"), app("Ayarlar"), app("İnternet"), app("Başka")];
        let names = |t: &str| search(&apps, t).into_iter().map(|i| apps[i].name.as_str()).collect::<Vec<_>>();
        assert_eq!(names("ayar"), ["Ayarlar", "Sistem Ayarları"]);
        assert_eq!(names("internet"), ["İnternet"]);
        assert_eq!(names("BASKA"), ["Başka"]);
        assert_eq!(names("  "), ["Sistem Ayarları", "Ayarlar", "İnternet", "Başka"]);
        assert!(names("zzz").is_empty());
    }

    #[test]
    fn windows_find_their_application() {
        let apps = [parse("org.kde.dolphin", FILE, "").unwrap(), app("Konsole")];
        for id in ["org.kde.dolphin", "org.kde.dolphin.desktop", "/usr/share/applications/org.kde.dolphin.desktop", "Dolphin", "dolphin"] {
            assert_eq!(of_window(&apps, id).map(|a| a.id.as_str()), Some("org.kde.dolphin"), "{id}");
        }
        assert_eq!(of_window(&apps, "nothing"), None);
        assert_eq!(of_window(&apps, ""), None);
    }

    #[test]
    fn a_hidden_entry_of_the_user_wins() {
        let dir = tempfile::tempdir().unwrap();
        let (own, system) = (dir.path().join("own"), dir.path().join("sys"));
        for (base, text) in [(&own, "[Desktop Entry]\nHidden=true\n"), (&system, FILE)] {
            fs::create_dir_all(base.join("applications/kde")).unwrap();
            fs::write(base.join("applications/kde/d.desktop"), text).unwrap();
        }
        let page = FILE.replace("Icon=", "NoDisplay=true\nIcon=");
        fs::write(system.join("applications/kcm_x.desktop"), &page).unwrap();
        fs::write(system.join("applications/other.desktop"), &page).unwrap();
        let (apps, pages) = read_all(std::slice::from_ref(&system));
        assert_eq!((apps.len(), apps[0].id.as_str(), pages.len(), pages[0].id.as_str()), (1, "kde-d", 1, "kcm_x"));
        assert!(read_all(&[own, system]).0.is_empty());
    }
}

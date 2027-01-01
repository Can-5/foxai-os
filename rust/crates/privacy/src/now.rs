//! Who uses camera and microphone at this moment, and which Flatpak programs
//! may do what.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use foxai_update_core::system::run;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sense {
    Microphone,
    Camera,
    Screen,
}

/// What is used, and by whom. Programs of other users are not seen.
pub type Users = BTreeSet<(Sense, String)>;

pub fn users() -> Result<Users> {
    let mut all = streams(&serde_json::from_str(&run("pw-dump", &[])?)?);
    all.extend(devices(Path::new("/proc")));
    Ok(all)
}

/// Who takes sound or pictures in through PipeWire. What a program is connected
/// to counts more than what it says about itself.
fn streams(dump: &Value) -> Users {
    let all: Vec<&Value> = dump.as_array().into_iter().flatten().collect();
    let nodes: HashMap<u64, &Value> = all.iter().filter_map(|n| Some((n["id"].as_u64()?, &n["info"]["props"]))).filter(|(_, p)| p["node.name"].is_string() || p["media.class"].is_string()).collect();
    let mut from: HashMap<u64, Vec<u64>> = HashMap::new();
    for info in all.iter().map(|n| &n["info"]) {
        if let (Some(source), Some(taker)) = (info["output-node-id"].as_u64(), info["input-node-id"].as_u64()) {
            from.entry(taker).or_default().push(source);
        }
    }
    let mut found = Users::new();
    for (id, p) in &nodes {
        let linked: Vec<&Value> = from.get(id).into_iter().flatten().filter_map(|s| nodes.get(s).copied()).collect();
        let senses: Vec<Sense> = if linked.is_empty() { declared(p).into_iter().collect() } else { linked.into_iter().filter_map(source).collect() };
        let text = |k: &str| p[k].as_str().filter(|t| !t.is_empty());
        let name = text("application.name").or(text("application.process.binary")).or(text("node.name")).unwrap_or("Bilinmeyen program");
        let name: String = name.chars().filter(|c| !c.is_control()).take(80).collect();
        found.extend(senses.into_iter().map(|s| (s, name.clone())));
    }
    found
}

/// What comes out of this node. Sound of the speakers is no microphone.
fn source(p: &Value) -> Option<Sense> {
    match p["media.class"].as_str()? {
        c if c.starts_with("Audio/Source") || c.starts_with("Audio/Duplex") => Some(Sense::Microphone),
        "Video/Source" if p["media.role"] == "Camera" || matches!(p["device.api"].as_str(), Some("v4l2" | "libcamera")) => Some(Sense::Camera),
        "Video/Source" | "Stream/Output/Video" => Some(Sense::Screen),
        _ => None,
    }
}

/// A stream that waits for a connection, by its own words.
fn declared(p: &Value) -> Option<Sense> {
    // pw-dump writes true as a word of JSON, some programs as text.
    let on = |k: &str| p[k] == true || p[k] == "true";
    match p["media.class"].as_str()? {
        // Plasma's level meters listen to the output, not to a microphone.
        "Stream/Input/Audio" if !on("stream.monitor") && !on("stream.capture.sink") => Some(Sense::Microphone),
        "Stream/Input/Video" if p["media.role"] == "Camera" => Some(Sense::Camera),
        "Stream/Input/Video" => Some(Sense::Screen),
        _ => None,
    }
}

/// Programs that hold a camera or a microphone open without PipeWire.
fn devices(proc: &Path) -> Users {
    let mut all = Users::new();
    for process in fs::read_dir(proc).into_iter().flatten().flatten() {
        // These open them for others, who are listed above. Their place on the
        // disk is asked, because a program can call itself anything.
        let program = fs::read_link(process.path().join("exe")).unwrap_or_default();
        if ["/usr/bin/pipewire", "/usr/bin/wireplumber"].iter().any(|p| program == Path::new(p)) {
            continue;
        }
        let files = fs::read_dir(process.path().join("fd")).into_iter().flatten().flatten();
        let senses: BTreeSet<Sense> = files.filter_map(|f| sense(fs::read_link(f.path()).ok()?.to_str()?)).collect();
        if !senses.is_empty() {
            let name = fs::read_to_string(process.path().join("comm")).unwrap_or_default().trim().to_string();
            all.extend(senses.into_iter().map(|s| (s, name.clone())));
        }
    }
    all
}

/// "/dev/snd/pcmC0D0c" records, the same with a "p" plays.
fn sense(file: &str) -> Option<Sense> {
    if file.starts_with("/dev/video") {
        return Some(Sense::Camera);
    }
    (file.starts_with("/dev/snd/pcm") && file.ends_with('c')).then_some(Sense::Microphone)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flatpak {
    pub id: String,
    pub name: String,
    /// Which of `RIGHTS` it has now.
    pub has: Vec<bool>,
    /// The user has changed something here before.
    pub changed: bool,
}

/// One thing a program may do, and every word in Flatpak's list that allows it.
pub struct Right {
    pub name: &'static str,
    pub about: &'static str,
    /// Key in the list, the words that count, and the option that sets them.
    context: &'static [(&'static str, &'static [&'static str], &'static str)],
    /// Services of the desktop that do the same for whoever may talk to them.
    services: &'static [&'static str],
}

impl Right {
    /// A way out of the box is shown only where a program has it or had it.
    pub fn on_request(&self) -> bool {
        !self.services.is_empty()
    }
}

pub const RIGHTS: [Right; 5] = [
    Right { name: "Bütün dosyalarım", about: "Ev klasörünün tümünü okuyabilir", context: &[("filesystems", &["home", "host", "host-root"], "filesystem")], services: &[] },
    Right { name: "İnternet", about: "Ağa bağlanabilir", context: &[("shared", &["network"], "share")], services: &[] },
    Right { name: "Aygıtlar", about: "Kamera, USB aygıtları, klavye ya da oyun kolu gibi aygıtlara doğrudan ulaşabilir", context: &[("devices", &["all", "usb", "input"], "device")], services: &[] },
    Right { name: "Ses", about: "Ses çalabilir ve mikrofonu dinleyebilir", context: &[("sockets", &["pulseaudio"], "socket")], services: &[] },
    Right {
        name: "Kutunun dışına çıkma",
        about: "Bilgisayarda sizin adınıza her komutu çalıştırabilir. Açıkken öteki izinleri kapatmak bu programı durdurmaz. Kod düzenleyiciler bunu terminal için ister.",
        context: &[("sockets", &["session-bus"], "socket")],
        services: &["org.freedesktop.Flatpak", "org.freedesktop.systemd1"],
    },
];

/// Everything in Flatpak's list that gives this right: option and word.
fn given<'a>(text: &'a str, r: &Right) -> Vec<(&'static str, &'a str)> {
    let section = |name: &'static str| {
        text.lines().skip_while(move |l| l.trim() != name).skip(1).take_while(|l| !l.starts_with('[')).filter_map(|l| l.split_once('='))
    };
    let mut out = Vec::new();
    for (key, words, kind) in r.context {
        let list = section("[Context]").find(|(k, _)| k == key).map_or("", |(_, v)| v);
        // "home:ro" still reads everything.
        let counts = |w: &&str| words.contains(&bare(w)) || (*kind == "filesystem" && is_all_of_home(bare(w)));
        out.extend(list.split(';').filter(counts).map(|w| (*kind, w)));
    }
    for (name, how) in section("[Session Bus Policy]") {
        let covers = |s: &&str| match name.strip_suffix(".*") {
            Some(start) => s.strip_prefix(start).is_some_and(|rest| rest.is_empty() || rest.starts_with('.')),
            None => *s == name,
        };
        let kind = match how.trim() {
            "talk" => "talk-name",
            "own" => "own-name",
            _ => continue,
        };
        if r.services.iter().any(covers) {
            out.push((kind, name));
        }
    }
    out
}

fn bare(word: &str) -> &str {
    word.split(':').next().unwrap_or_default()
}

/// The home folder or one above it, written as a path.
fn is_all_of_home(word: &str) -> bool {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let real = fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
    if word == "/" {
        return true;
    }
    let word = word.trim_end_matches('/');
    matches!(word, "~" | "/var/home") || (word.starts_with('/') && [home, real].iter().any(|h| h.starts_with(word)))
}

fn rights(text: &str) -> Vec<bool> {
    RIGHTS.iter().map(|r| !given(text, r).is_empty()).collect()
}

pub fn flatpaks() -> Result<Vec<Flatpak>> {
    let list = run("flatpak", &["list", "--app", "--columns=application,name"])?;
    let mut all: Vec<Flatpak> = list
        .lines()
        .filter_map(|l| {
            let (id, name) = l.split_once('\t')?;
            let id = id.trim();
            if !is_id(id) {
                return None;
            }
            Some(Flatpak {
                has: rights(&run("flatpak", &["info", "--show-permissions", id]).ok()?),
                changed: overrides().join(id).exists(),
                name: name.trim().into(),
                id: id.into(),
            })
        })
        .collect();
    all.sort_by_key(|a| a.name.to_lowercase());
    all.dedup_by(|a, b| a.id == b.id);
    Ok(all)
}

fn overrides() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or(home.join(".local/share")).join("flatpak/overrides")
}

fn is_id(id: &str) -> bool {
    id.contains('.') && !id.starts_with(['.', '-']) && id.len() < 256 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
}

/// Takes one right from a program, or gives it, for this user only.
pub fn set_right(id: &str, right: usize, on: bool) -> Result<()> {
    let Some(r) = RIGHTS.get(right).filter(|_| is_id(id)) else { bail!("Böyle bir izin yok") };
    let args: Vec<String> = if on {
        // Back to what the program came with, "home:ro" for example, and not more.
        let own = run("flatpak", &["info", "--show-metadata", id])?;
        let own: Vec<String> = given(&own, r).into_iter().map(|(kind, w)| format!("--{kind}={w}")).collect();
        match r.context {
            _ if !own.is_empty() => own,
            [(_, words, kind), ..] if !r.on_request() => vec![format!("--{kind}={}", words[0])],
            _ => bail!("Program bu izni istemiyor"),
        }
    } else {
        let now = run("flatpak", &["info", "--show-permissions", id])?;
        let usual = r.context.iter().flat_map(|(_, words, kind)| words.iter().map(move |w| (*kind, *w)));
        let all: BTreeSet<(&str, &str)> = usual.chain(given(&now, r).into_iter().map(|(kind, w)| (kind, bare(w)))).collect();
        all.into_iter()
            .map(|(kind, w)| match kind {
                "share" => format!("--unshare={w}"),
                // There is no other word for taking a name away.
                "talk-name" | "own-name" => format!("--no-talk-name={w}"),
                _ => format!("--no{kind}={w}"),
            })
            .collect()
    };
    let mut all = vec!["override", "--user"];
    all.extend(args.iter().map(String::as_str));
    all.push(id);
    run("flatpak", &all)?;
    let now = rights(&run("flatpak", &["info", "--show-permissions", id])?);
    if now.get(right) != Some(&on) {
        bail!("Flatpak izni değiştirmedi");
    }
    Ok(())
}

/// Back to what the program came with.
pub fn reset(id: &str) -> Result<()> {
    if !is_id(id) {
        bail!("Böyle bir program yok");
    }
    run("flatpak", &["override", "--user", "--reset", id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: u64, props: Value) -> Value {
        serde_json::json!({ "id": id, "info": { "props": props } })
    }

    #[test]
    fn listeners_are_told_apart() {
        let dump = serde_json::json!([
            node(1, serde_json::json!({ "media.class": "Stream/Input/Audio", "application.name": "Görüşme" })),
            node(2, serde_json::json!({ "media.class": "Stream/Input/Audio", "application.name": "Ölçer", "stream.monitor": "true" })),
            node(3, serde_json::json!({ "media.class": "Stream/Input/Audio", "application.name": "Ölçer", "stream.capture.sink": true })),
            node(4, serde_json::json!({ "media.class": "Stream/Input/Video", "node.name": "obs" })),
            node(5, serde_json::json!({ "media.class": "Stream/Input/Video", "media.role": "Camera", "node.name": "cam" })),
            node(6, serde_json::json!({ "media.class": "Audio/Source" })),
            { "info": null },
        ]);
        let found: Vec<_> = streams(&dump).into_iter().collect();
        assert_eq!(found, [(Sense::Microphone, "Görüşme".into()), (Sense::Camera, "cam".into()), (Sense::Screen, "obs".into())]);
        assert!(streams(&Value::Null).is_empty());
    }

    #[test]
    fn a_connection_counts_more_than_words() {
        let link = |from: u64, to: u64| serde_json::json!({ "id": from * 100 + to, "info": { "output-node-id": from, "input-node-id": to, "props": {} } });
        let dump = serde_json::json!([
            node(1, serde_json::json!({ "media.class": "Audio/Source", "node.name": "mic" })),
            node(2, serde_json::json!({ "media.class": "Audio/Sink", "node.name": "speaker" })),
            node(3, serde_json::json!({ "media.class": "Stream/Input/Audio/Internal", "node.name": "gizli" })),
            node(4, serde_json::json!({ "media.class": "Stream/Input/Audio", "node.name": "yalancı", "stream.monitor": true })),
            node(5, serde_json::json!({ "media.class": "Stream/Input/Audio", "node.name": "kayıtçı" })),
            node(6, serde_json::json!({ "node.name": "adsız" })),
            node(7, serde_json::json!({ "media.class": "Video/Source", "device.api": "v4l2", "node.name": "webcam" })),
            node(8, serde_json::json!({ "media.class": "Stream/Input/Video", "node.name": "tarayıcı" })),
            link(1, 3), link(1, 4), link(2, 5), link(1, 6), link(7, 8),
        ]);
        let found: Vec<_> = streams(&dump).into_iter().collect();
        let mic = |n: &str| (Sense::Microphone, n.to_string());
        assert_eq!(found, [mic("adsız"), mic("gizli"), mic("yalancı"), (Sense::Camera, "tarayıcı".into())]);
    }

    #[test]
    fn held_devices_are_found() {
        let dir = tempfile::tempdir().unwrap();
        for (pid, name, exe, file) in [
            ("1", "zoom\n", "/usr/bin/zoom", "/dev/video0"), ("2", "pipewire\n", "/usr/bin/pipewire", "/dev/video0"), ("3", "sh\n", "/usr/bin/sh", "/dev/null"),
            ("4", "pipewire\n", "/home/a/x", "/dev/snd/pcmC0D0c"), ("5", "mpv\n", "/usr/bin/mpv", "/dev/snd/pcmC0D0p"),
        ] {
            fs::create_dir_all(dir.path().join(pid).join("fd")).unwrap();
            fs::write(dir.path().join(pid).join("comm"), name).unwrap();
            std::os::unix::fs::symlink(exe, dir.path().join(pid).join("exe")).unwrap();
            std::os::unix::fs::symlink(file, dir.path().join(pid).join("fd/3")).unwrap();
        }
        assert_eq!(devices(dir.path()).into_iter().collect::<Vec<_>>(), [(Sense::Microphone, "pipewire".into()), (Sense::Camera, "zoom".into())]);
    }

    #[test]
    fn rights_are_read_from_the_right_place() {
        let text = "[Context]\nshared=network;ipc;\nsockets=x11;wayland;\ndevices=dri;\nfilesystems=xdg-download;home:ro;\n\n[Session Bus Policy]\nsockets=pulseaudio\n";
        assert_eq!(rights(text), [true, true, false, false, false]);
        assert_eq!(rights(""), [false; 5]);
        let all = |text: &str| rights(text).iter().filter(|h| **h).count();
        assert!(rights("[Context]\ndevices=dri;input;\n")[2] && rights("[Context]\ndevices=usb;\n")[2]);
        for (policy, out) in [("org.freedesktop.Flatpak=talk", true), ("org.freedesktop.*=own", true), ("org.freedesktop.Flatpak=none", false),
            ("org.freedesktop.Flatpak.Extra=talk", false), ("org.freedesktop.Notifications=talk", false)] {
            assert_eq!(rights(&format!("[Context]\nshared=ipc;\n\n[Session Bus Policy]\n{policy}\n"))[4], out, "{policy}");
        }
        assert!(rights("[Context]\nsockets=session-bus;\n")[4]);
        // Another bus is another matter.
        assert_eq!(all("[System Bus Policy]\norg.freedesktop.Flatpak=talk\n"), 0);
        for (list, all) in [("/home", true), ("/", true), ("~/", true), ("/var/home:ro", true), ("host:ro", true), ("host-root", true), ("!home", false), ("~/Belgeler", false), ("/mnt;", false), ("host-os;", false)] {
            assert_eq!(rights(&format!("[Context]\nfilesystems={list}\n"))[0], all, "{list}");
        }
        assert!(is_id("org.kde.krita") && !is_id("--system") && !is_id("a/../b.c") && !is_id("krita"));
    }
}

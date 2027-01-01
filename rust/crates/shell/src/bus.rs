//! D-Bus: the shell's own name, the desktop's light or dark wish, and what
//! ends a session.

use std::collections::HashMap;
use std::path::PathBuf;
use std::thread;

use smithay_client_toolkit::reexports::calloop::channel::Sender;
use foxai_update_core::color::{Rgb, from_portal};
use foxai_update_core::look::accent_now;
use zbus::blocking::fdo::DBusProxy;
use zbus::blocking::{Connection, MessageIterator, Proxy, connection};
use zbus::{MatchRule, interface, message};
use zbus::zvariant::{OwnedValue, Value};

use crate::island::{Power, Track};
use crate::view::Badge;

const NAME: &str = "org.foxai.Shell";
const PATH: &str = "/org/foxai/Shell";

pub enum Call {
    Toggle,
    Dark(bool),
    Accent(Option<Rgb>),
    /// FoxAI Style or FoxAI Time changed the settings.
    Reload,
    /// FoxAI Time deletes what was counted.
    ForgetTimes,
    Locked(bool),
    /// The connection that says it, the program it speaks for, and what.
    Badge(String, String, Badge),
    /// A connection ended.
    Gone(String),
    /// What the search with this number found.
    Files(u64, Vec<PathBuf>),
    Track(Option<Track>),
    Power(Option<Power>),
}

struct Service(Sender<Call>);

#[interface(name = "org.foxai.Shell1")]
impl Service {
    /// Opens or closes the launcher.
    fn toggle_launcher(&self) {
        let _ = self.0.send(Call::Toggle);
    }

    /// Deletes the counted times, also those that are in no file yet.
    fn forget_times(&self) {
        let _ = self.0.send(Call::ForgetTimes);
    }

    /// Reads the settings again, and writes what was counted.
    fn reload(&self) {
        let _ = self.0.send(Call::Reload);
    }
}

/// Fails when another shell runs already.
pub fn serve(tell: Sender<Call>) -> zbus::Result<Connection> {
    connection::Builder::session()?.serve_at(PATH, Service(tell))?.name(NAME)?.build()
}

/// What `foxai-shell ac` does: asks the running shell.
pub fn toggle() -> zbus::Result<()> {
    let bus = Connection::session()?;
    bus.call_method(Some(NAME), PATH, Some("org.foxai.Shell1"), "ToggleLauncher", &())?;
    Ok(())
}

pub fn follow_desktop(tell: Sender<Call>) {
    thread::spawn(move || {
        if let Err(e) = watch(&tell) {
            eprintln!("Masaüstü teması okunamadı: {e}");
        }
    });
}

fn watch(tell: &Sender<Call>) -> zbus::Result<()> {
    const SPACE: &str = "org.freedesktop.appearance";
    let apply = |key: &str, v: Value| {
        let call = match key {
            "color-scheme" => Call::Dark(u32::try_from(v).unwrap_or(0) == 1),
            "accent-color" => Call::Accent(accent_now(<(f64, f64, f64)>::try_from(v).ok().and_then(from_portal))),
            _ => return,
        };
        let _ = tell.send(call);
    };
    let bus = Connection::session()?;
    let portal = Proxy::new(&bus, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Settings")?;
    let changes = portal.receive_signal("SettingChanged")?;
    for key in ["color-scheme", "accent-color"] {
        // Older portals know no accent.
        if let Ok(now) = portal.call::<_, _, OwnedValue>("ReadOne", &(SPACE, key)) {
            apply(key, now.into());
        }
    }
    for change in changes {
        let body = change.body();
        let (space, key, value): (String, String, Value) = body.deserialize()?;
        if space == SPACE {
            apply(&key, value);
        }
    }
    Ok(())
}

/// Listens to what programs report about themselves, in the way that Plasma's
/// own task bar understands, and to the lock of the screen.
pub fn follow_programs(tell: Sender<Call>) {
    thread::spawn(move || {
        if let Err(e) = listen(&tell) {
            eprintln!("Programların bildirdikleri okunamadı: {e}");
        }
    });
}

fn listen(tell: &Sender<Call>) -> zbus::Result<()> {
    const LAUNCHER: &str = "com.canonical.Unity.LauncherEntry";
    const SAVER: &str = "org.freedesktop.ScreenSaver";
    let bus = Connection::session()?;
    let daemon = DBusProxy::new(&bus)?;
    let signal = || MatchRule::builder().msg_type(message::Type::Signal);
    for rule in [
        signal().interface(LAUNCHER)?.member("Update")?.build(),
        signal().sender(SAVER)?.interface(SAVER)?.member("ActiveChanged")?.path("/ScreenSaver")?.build(),
        signal().sender("org.freedesktop.DBus")?.member("NameOwnerChanged")?.build(),
    ] {
        daemon.add_match_rule(rule)?;
    }
    for message in MessageIterator::from(&bus) {
        let message = message?;
        let header = message.header();
        // Meant for everybody. One for us alone came past the rules above.
        if header.destination().is_some() {
            continue;
        }
        let body = message.body();
        let interface = header.interface().map(|i| i.as_str()).unwrap_or_default();
        let call = match (interface, header.member().map(|m| m.as_str()).unwrap_or_default()) {
            (LAUNCHER, "Update") => {
                let (Some(sender), Ok((uri, said))) = (header.sender(), body.deserialize::<(String, HashMap<String, Value>)>()) else { continue };
                let Some(id) = program(&uri) else { continue };
                Call::Badge(sender.to_string(), id.into(), badge(&said))
            }
            (SAVER, "ActiveChanged") => Call::Locked(body.deserialize().unwrap_or(false)),
            ("org.freedesktop.DBus", "NameOwnerChanged") => match body.deserialize::<(String, String, String)>() {
                Ok((name, _, new)) if new.is_empty() && name.starts_with(':') => Call::Gone(name),
                _ => continue,
            },
            _ => continue,
        };
        if tell.send(call).is_err() {
            break;
        }
    }
    Ok(())
}

/// "application://org.kde.x.desktop"
fn program(uri: &str) -> Option<&str> {
    let id = uri.strip_prefix("application://")?;
    Some(id.strip_suffix(".desktop").unwrap_or(id)).filter(|id| !id.is_empty() && id.len() < 200)
}

fn badge(said: &HashMap<String, Value>) -> Badge {
    let yes = |k: &str| said.get(k).is_some_and(|v| matches!(v, Value::Bool(true)));
    let count = match said.get("count") {
        Some(Value::I64(n)) => u32::try_from(*n).ok(),
        Some(Value::I32(n)) => u32::try_from(*n).ok(),
        Some(Value::U32(n)) => Some(*n),
        _ => None,
    };
    let progress = match said.get("progress") {
        Some(Value::F64(p)) if p.is_finite() => Some(p.clamp(0.0, 1.0) as f32),
        _ => None,
    };
    Badge {
        count: count.filter(|n| *n > 0 && yes("count-visible")),
        progress: progress.filter(|_| yes("progress-visible")),
        urgent: yes("urgent"),
    }
}

/// Hands a text to Plasma's clipboard, which keeps it when the launcher closes.
pub fn copy(text: String) {
    thread::spawn(move || {
        let result = Connection::session().and_then(|bus| {
            bus.call_method(Some("org.kde.klipper"), "/klipper", Some("org.kde.klipper.klipper"), "setClipboardContents", &(text.as_str(),))
        });
        if let Err(e) = result {
            eprintln!("Panoya kopyalanamadı: {e}");
        }
    });
}

/// Music and battery for the island. Called once, when there is one.
pub fn follow_island(tell: Sender<Call>) {
    let other = tell.clone();
    thread::spawn(move || {
        if let Err(e) = music(&tell) {
            eprintln!("Çalan müzik okunamadı: {e}");
        }
    });
    thread::spawn(move || {
        if let Err(e) = battery(&other) {
            eprintln!("Pil okunamadı: {e}");
        }
    });
}

const PLAYER: &str = "org.mpris.MediaPlayer2";
const PLAYER_PATH: &str = "/org/mpris/MediaPlayer2";
const CONTROL: &str = "org.mpris.MediaPlayer2.Player";

fn music(tell: &Sender<Call>) -> zbus::Result<()> {
    let bus = Connection::session()?;
    let daemon = DBusProxy::new(&bus)?;
    let signal = || MatchRule::builder().msg_type(message::Type::Signal);
    daemon.add_match_rule(signal().path(PLAYER_PATH)?.interface("org.freedesktop.DBus.Properties")?.member("PropertiesChanged")?.build())?;
    daemon.add_match_rule(signal().sender("org.freedesktop.DBus")?.member("NameOwnerChanged")?.arg0ns(PLAYER)?.build())?;
    let messages = MessageIterator::from(&bus);
    // Questions go over a connection of their own, or they would fill the one
    // that listens.
    let ask = Connection::session()?;
    let mut last = None;
    let look = |last: &mut Option<Track>| -> zbus::Result<bool> {
        let now = track(&ask)?;
        let new = now != *last;
        last.clone_from(&now);
        Ok(!new || tell.send(Call::Track(now)).is_ok())
    };
    look(&mut last)?;
    for message in messages {
        let message = message?;
        let member = message.header().member().map(|m| m.to_string()).unwrap_or_default();
        if matches!(member.as_str(), "PropertiesChanged" | "NameOwnerChanged") && !look(&mut last)? {
            break;
        }
    }
    Ok(())
}

/// The one that plays, or else one that waits.
fn track(bus: &Connection) -> zbus::Result<Option<Track>> {
    let names = DBusProxy::new(bus)?.list_names()?;
    let mut waiting = None;
    for name in names.iter().map(|n| n.as_str()).filter(|n| n.starts_with(PLAYER)).take(16) {
        // A player that is just leaving answers nothing.
        let Ok(player) = Proxy::new(bus, name.to_string(), PLAYER_PATH, CONTROL) else { continue };
        let Ok(state) = player.get_property::<String>("PlaybackStatus") else { continue };
        let Ok(about) = player.get_property::<HashMap<String, OwnedValue>>("Metadata") else { continue };
        let Some(found) = described(name, &state, &about) else { continue };
        if found.playing {
            return Ok(Some(found));
        }
        waiting.get_or_insert(found);
    }
    Ok(waiting)
}

fn described(player: &str, state: &str, about: &HashMap<String, OwnedValue>) -> Option<Track> {
    // Any program can claim anything here, also lines and lines of it.
    let clean = |t: &str| t.chars().filter(|c| !c.is_control()).take(120).collect::<String>().trim().to_string();
    let title = about.get("xesam:title").and_then(|v| <&str>::try_from(v).ok()).map(clean).unwrap_or_default();
    let artist = match about.get("xesam:artist").map(|v| &**v) {
        Some(Value::Array(a)) => a.iter().find_map(|v| <&str>::try_from(v).ok()).map(clean).unwrap_or_default(),
        _ => String::new(),
    };
    (!title.is_empty() && matches!(state, "Playing" | "Paused")).then(|| Track { player: player.into(), title, artist, playing: state == "Playing" })
}

pub fn control(player: String, what: &'static str) {
    thread::spawn(move || {
        let result = Connection::session().and_then(|bus| bus.call_method(Some(player.as_str()), PLAYER_PATH, Some(CONTROL), what, &()));
        if let Err(e) = result {
            eprintln!("Oynatıcı yanıt vermedi: {e}");
        }
    });
}

fn battery(tell: &Sender<Call>) -> zbus::Result<()> {
    let bus = Connection::system()?;
    let display: Proxy = zbus::blocking::proxy::Builder::new(&bus)
        .destination("org.freedesktop.UPower")?
        .path("/org/freedesktop/UPower/devices/DisplayDevice")?
        .interface("org.freedesktop.UPower.Device")?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()?;
    let read = || -> Option<Power> {
        let there: bool = display.get_property("IsPresent").ok()?;
        let percent: f64 = display.get_property("Percentage").ok()?;
        let state: u32 = display.get_property("State").ok()?;
        // 1: charging.
        there.then_some(Power { percent: percent.clamp(0.0, 100.0).round() as u8, charging: state == 1 })
    };
    let rule = MatchRule::builder()
        .msg_type(message::Type::Signal)
        .sender("org.freedesktop.UPower")?
        .path("/org/freedesktop/UPower/devices/DisplayDevice")?
        .member("PropertiesChanged")?
        .build();
    let changes = MessageIterator::for_match_rule(rule, &bus, None)?;
    let mut last = read();
    let _ = tell.send(Call::Power(last));
    for change in changes {
        change?;
        let now = read();
        if now != last {
            last = now;
            if tell.send(Call::Power(now)).is_err() {
                break;
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Leave {
    Lock,
    /// KDE's own question: sleep, restart, shut down or log out.
    Ask,
}

pub fn leave(how: Leave) {
    thread::spawn(move || {
        let result = Connection::session().and_then(|bus| match how {
            Leave::Lock => bus.call_method(Some("org.freedesktop.ScreenSaver"), "/ScreenSaver", Some("org.freedesktop.ScreenSaver"), "Lock", &()),
            Leave::Ask => bus.call_method(Some("org.kde.LogoutPrompt"), "/LogoutPrompt", Some("org.kde.LogoutPrompt"), "promptAll", &()),
        });
        if let Err(e) = result {
            eprintln!("Oturum isteği iletilemedi: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_players_say_is_taken_with_care() {
        let said = |title: &str| HashMap::from([
            ("xesam:title".to_string(), OwnedValue::try_from(Value::from(title.to_string())).unwrap()),
            ("xesam:artist".to_string(), OwnedValue::try_from(Value::from(vec!["Biri", "Öteki"])).unwrap()),
        ]);
        let t = described("p", "Playing", &said("Bir\nşarkı")).unwrap();
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.playing), ("Birşarkı", "Biri", true));
        assert_eq!(described("p", "Playing", &said(&"x".repeat(9999))).unwrap().title.len(), 120);
        assert!(described("p", "Stopped", &said("a")).is_none() && described("p", "Playing", &said(" \n")).is_none());
        assert!(described("p", "Playing", &HashMap::new()).is_none());
    }

    #[test]
    fn badges_are_taken_with_care() {
        let said = |items: &[(&str, Value<'static>)]| badge(&items.iter().map(|(k, v)| (k.to_string(), v.try_clone().unwrap())).collect());
        let all = said(&[("count", Value::I64(7)), ("count-visible", true.into()), ("progress", Value::F64(7.0)), ("progress-visible", true.into())]);
        assert_eq!(all, Badge { count: Some(7), progress: Some(1.0), urgent: false });
        assert_eq!(said(&[("count", Value::I64(7))]), Badge::default());
        assert_eq!(said(&[("count", Value::I64(-1)), ("count-visible", true.into())]), Badge::default());
        assert_eq!(said(&[("progress", Value::F64(f64::NAN)), ("progress-visible", true.into())]), Badge::default());
        assert_eq!(program("application://org.kde.x.desktop"), Some("org.kde.x"));
        assert_eq!((program("file:///x"), program("application://")), (None, None));
    }
}

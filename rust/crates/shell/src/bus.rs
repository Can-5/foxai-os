//! D-Bus: the shell's own name, the desktop's light or dark wish, and what
//! ends a session.

use std::path::PathBuf;
use std::thread;

use smithay_client_toolkit::reexports::calloop::channel::Sender;
use zbus::blocking::{Connection, Proxy, connection};
use zbus::interface;
use zbus::zvariant::{OwnedValue, Value};

const NAME: &str = "org.foxai.Shell";
const PATH: &str = "/org/foxai/Shell";

pub enum Call {
    Toggle,
    Dark(bool),
    /// What the search with this number found.
    Files(u64, Vec<PathBuf>),
}

struct Service(Sender<Call>);

#[interface(name = "org.foxai.Shell1")]
impl Service {
    /// Opens or closes the launcher.
    fn toggle_launcher(&self) {
        let _ = self.0.send(Call::Toggle);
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
    const KEY: (&str, &str) = ("org.freedesktop.appearance", "color-scheme");
    let apply = |v: u32| {
        let _ = tell.send(Call::Dark(v == 1));
    };
    let bus = Connection::session()?;
    let portal = Proxy::new(&bus, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Settings")?;
    let changes = portal.receive_signal("SettingChanged")?;
    let now: OwnedValue = portal.call("ReadOne", &KEY)?;
    apply(u32::try_from(now).unwrap_or(0));
    for change in changes {
        let body = change.body();
        let (space, key, value): (String, String, Value) = body.deserialize()?;
        if (space.as_str(), key.as_str()) == KEY {
            apply(u32::try_from(value).unwrap_or(0));
        }
    }
    Ok(())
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

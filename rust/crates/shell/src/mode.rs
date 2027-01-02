//! What a mode holds: a power profile, quiet and being awake. Each is lent by
//! a service for as long as our connection to it lives, so a shell that ends
//! in any way gives everything back.

use std::collections::HashMap;
use std::sync::mpsc::{Sender, channel};
use std::thread;

use foxai_update_core::dock::Mode;
use zbus::blocking::Connection;
use zbus::zvariant::Value;

const WHO: &str = "FoxAI Shell";

/// Only the connections are kept; closing them is the way back.
#[derive(Default)]
struct Held(Vec<Connection>);

/// Takes up modes in a thread of its own, because services may be slow.
pub fn keeper() -> Sender<(Mode, bool)> {
    let (tell, told) = channel::<(Mode, bool)>();
    thread::spawn(move || {
        let mut held = Held::default();
        for (mode, say) in told {
            // First back to normal: two profiles must not fight.
            held.0.clear();
            for (what, result) in take(mode) {
                match result {
                    Ok(bus) => held.0.push(bus),
                    Err(e) => eprintln!("{}: {what} olmadı: {e}", mode.label()),
                }
            }
            if say && let Err(e) = show(mode) {
                eprintln!("Mod gösterilemedi: {e}");
            }
        }
    });
    tell
}

fn take(mode: Mode) -> Vec<(&'static str, zbus::Result<Connection>)> {
    match mode {
        Mode::Normal => vec![],
        Mode::Game => vec![("güç profili", profile("performance", mode)), ("sessizlik", quiet(mode)), ("açık ekran", screen(mode))],
        Mode::Code => vec![("uyanık kalma", awake(mode))],
        Mode::Laptop => vec![("güç profili", profile("power-saver", mode))],
    }
}

fn profile(name: &str, mode: Mode) -> zbus::Result<Connection> {
    const SERVICE: &str = "net.hadess.PowerProfiles";
    let bus = Connection::system()?;
    bus.call_method(Some(SERVICE), "/net/hadess/PowerProfiles", Some(SERVICE), "HoldProfile", &(name, mode.label(), "org.foxai.Shell"))?;
    Ok(bus)
}

fn quiet(mode: Mode) -> zbus::Result<Connection> {
    const SERVICE: &str = "org.freedesktop.Notifications";
    let bus = Connection::session()?;
    let none: HashMap<&str, Value> = HashMap::new();
    bus.call_method(Some(SERVICE), "/org/freedesktop/Notifications", Some(SERVICE), "Inhibit", &("org.foxai.Shell", mode.label(), none))?;
    Ok(bus)
}

fn screen(mode: Mode) -> zbus::Result<Connection> {
    const SERVICE: &str = "org.freedesktop.ScreenSaver";
    let bus = Connection::session()?;
    bus.call_method(Some(SERVICE), "/ScreenSaver", Some(SERVICE), "Inhibit", &(WHO, mode.label()))?;
    Ok(bus)
}

fn awake(mode: Mode) -> zbus::Result<Connection> {
    let bus = Connection::session()?;
    bus.call_method(
        Some("org.freedesktop.PowerManagement"),
        "/org/freedesktop/PowerManagement/Inhibit",
        Some("org.freedesktop.PowerManagement.Inhibit"),
        "Inhibit",
        &(WHO, mode.label()),
    )?;
    Ok(bus)
}

/// Plasma's own short message in the middle of the screen. Notifications would
/// be silent in the game mode.
fn show(mode: Mode) -> zbus::Result<()> {
    let icon = match mode {
        Mode::Normal => "preferences-system",
        Mode::Game => "input-gaming",
        Mode::Code => "utilities-terminal",
        Mode::Laptop => "battery-good",
    };
    say(icon, if mode == Mode::Normal { "Normal mod" } else { mode.label() })
}

pub fn say(icon: &str, text: &str) -> zbus::Result<()> {
    Connection::session()?
        .call_method(Some("org.kde.plasmashell"), "/org/kde/osdService", Some("org.kde.osdService"), "showText", &(icon, text))
        .map(drop)
}

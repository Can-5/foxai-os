//! Talks to `foxai-updated` away from the window's thread. Reading needs no
//! service: the report is made from files everyone may read.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use eframe::egui;
use foxai_update_core::report::{BUS_NAME, BUS_PATH, Report};
use zbus::blocking::fdo::DBusProxy;
use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::{MatchRule, message};

const INTERFACE: &str = "org.foxai.Update1";

pub enum Ask {
    Report,
    Check,
    Prepare { force: bool },
    Rollback(String),
    Clean,
    Channel(&'static str),
    Mode(&'static str),
    Pause(u32),
    Driver(&'static str),
    Key,
    Protect(&'static str),
    Privacy(&'static str),
    TakeMoment,
    /// Zero: all.
    ForgetMoment(u64),
    KeepHistory(bool),
    Tidy(&'static str),
    Part(&'static str, bool),
    Restart,
}

pub enum Tell {
    Report(Box<Result<Report, String>>),
    Started,
    Progress(String),
    /// Empty when all went well.
    Finished(String),
    /// The service left the bus.
    Gone,
    /// The call itself was refused.
    Refused(String),
}

pub struct Bus {
    ask: Sender<Ask>,
    pub tell: Receiver<Tell>,
}

impl Bus {
    pub fn start(ctx: egui::Context) -> Bus {
        let (ask, asked) = channel::<Ask>();
        let (tell, told) = channel();
        let say = move |t: Tell| {
            let _ = tell.send(t);
            ctx.request_repaint();
        };
        let signals = say.clone();
        thread::spawn(move || {
            if let Err(e) = listen(&signals) {
                signals(Tell::Refused(format!("Güncelleme servisi dinlenemiyor: {e}")));
            }
        });
        thread::spawn(move || {
            let mut bus: Option<Connection> = None;
            for ask in asked {
                if let Ask::Report = ask {
                    #[cfg(debug_assertions)]
                    if let Some(r) = recorded() {
                        say(Tell::Report(Box::new(r)));
                        continue;
                    }
                    say(Tell::Report(Box::new(Report::collect().map_err(|e| format!("{e:#}")))));
                    continue;
                }
                if bus.is_none() {
                    bus = Connection::system().ok();
                }
                let Some(bus) = &bus else {
                    say(Tell::Refused("Sistem veri yoluna bağlanılamadı".into()));
                    continue;
                };
                let restart = matches!(ask, Ask::Restart);
                match call(bus, ask) {
                    Ok(()) if restart => {}
                    Ok(()) => say(Tell::Started),
                    Err(e) => say(Tell::Refused(explain(&e))),
                }
            }
        });
        Bus { ask, tell: told }
    }

    /// For windows that have nothing to ask the service.
    pub fn silent() -> Bus {
        Bus { ask: channel().0, tell: channel().1 }
    }

    pub fn ask(&self, ask: Ask) {
        let _ = self.ask.send(ask);
    }
}

/// Development builds can show a report taken from another machine, to look at
/// the window without updating this one. Release builds have no such door.
#[cfg(debug_assertions)]
fn recorded() -> Option<Result<Report, String>> {
    let path = std::env::var_os("FOXAI_HELLO_REPORT")?;
    let read = std::fs::read(path).map_err(|e| e.to_string());
    Some(read.and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string())))
}

fn call(bus: &Connection, ask: Ask) -> zbus::Result<()> {
    macro_rules! service {
        ($method:expr, $body:expr) => {
            bus.call_method(Some(BUS_NAME), BUS_PATH, Some(INTERFACE), $method, $body)
        };
    }
    match ask {
        Ask::Report => return Ok(()),
        Ask::Check => service!("Check", &()),
        Ask::Prepare { force } => service!("Prepare", &(force,)),
        Ask::Rollback(id) => service!("Rollback", &(id,)),
        Ask::Clean => service!("Clean", &()),
        Ask::Channel(name) => service!("SetChannel", &(name,)),
        Ask::Mode(name) => service!("SetMode", &(name,)),
        Ask::Driver(name) => service!("SetDriver", &(name,)),
        Ask::Key => service!("EnrollKey", &()),
        Ask::Protect(name) => service!("Protect", &(name,)),
        Ask::Privacy(name) => service!("SetPrivacy", &(name,)),
        Ask::TakeMoment => service!("TakeMoment", &()),
        Ask::ForgetMoment(m) => service!("ForgetMoment", &(m,)),
        Ask::KeepHistory(on) => service!("KeepHistory", &(on,)),
        Ask::Tidy(name) => service!("Tidy", &(name,)),
        Ask::Part(name, on) => service!("SetPart", &(name, on)),
        Ask::Pause(days) => service!("Pause", &(days,)),
        Ask::Restart => bus.call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            "Reboot",
            &(true,),
        ),
    }?;
    Ok(())
}

fn explain(e: &zbus::Error) -> String {
    match e {
        zbus::Error::MethodError(name, text, _) => match name.as_str() {
            "org.freedesktop.DBus.Error.ServiceUnknown" => {
                "Güncelleme servisi kurulu değil. foxai-update paketini kurun.".into()
            }
            _ => text.clone().unwrap_or_else(|| name.to_string()),
        },
        other => other.to_string(),
    }
}

fn listen(say: &impl Fn(Tell)) -> zbus::Result<()> {
    let bus = Connection::system()?;
    let service = MatchRule::builder()
        .msg_type(message::Type::Signal)
        .sender(BUS_NAME)?
        .interface(INTERFACE)?
        .path(BUS_PATH)?
        .build();
    let dbus = DBusProxy::new(&bus)?;
    dbus.add_match_rule(service)?;
    // The service may be stopped in the middle of a job, and then says nothing.
    let owner = MatchRule::builder()
        .msg_type(message::Type::Signal)
        .sender("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg(0, BUS_NAME)?
        .build();
    dbus.add_match_rule(owner)?;
    let messages = MessageIterator::from(&bus);

    // A job may have been started before this window. Asking must not start
    // the service.
    if dbus.name_has_owner(BUS_NAME.try_into()?)? {
        let service = Proxy::new(&bus, BUS_NAME, BUS_PATH, INTERFACE)?;
        if service.get_property::<bool>("Working")? {
            say(Tell::Progress("Güncelleme servisi çalışıyor".into()));
        }
    }

    for msg in messages {
        let msg = msg?;
        let header = msg.header();
        if header.message_type() != message::Type::Signal {
            continue;
        }
        let text = || msg.body().deserialize::<String>().unwrap_or_default();
        match header.member().map(|m| m.as_str()) {
            Some("Progress") => say(Tell::Progress(text())),
            Some("Finished") => say(Tell::Finished(text())),
            Some("NameOwnerChanged") => {
                let (_, _, new): (String, String, String) = msg.body().deserialize()?;
                if new.is_empty() {
                    say(Tell::Gone);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

//! FoxAI Security: how this computer is protected, and what can be reached
//! from the network.

use std::sync::mpsc::{Receiver, channel};
use std::thread;

use eframe::egui::{self, Align, Button, Layout, RichText, Ui};
use foxai_ui::bus::Ask;
use foxai_ui::theme::{self, palette};
use foxai_ui::{Session, question, quiet, title};
use foxai_update_core::security::{self, Finding, Fix, Level, Listener};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Page {
    Protection,
    Network,
}

struct Seen {
    findings: Vec<Finding>,
    listeners: Result<Vec<Listener>, String>,
}

struct App {
    session: Session,
    page: Page,
    seen: Option<Seen>,
    looking: Option<Receiver<Seen>>,
    question: Option<Fix>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> App {
        App { session: Session::new(cc), page: Page::Protection, seen: None, looking: None, question: None }
    }

    /// Asks the system, away from the window's thread.
    fn look(&mut self, ctx: egui::Context) {
        let Some(Ok(report)) = self.session.report.clone() else { return };
        let (tell, told) = channel();
        self.looking = Some(told);
        thread::spawn(move || {
            let _ = tell.send(Seen {
                findings: security::inspect(&report.available, &report.policy),
                listeners: security::listeners().map_err(|e| format!("{e:#}")),
            });
            ctx.request_repaint();
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if self.session.listen(ui) {
            self.look(ui.ctx().clone());
        }
        if let Some(seen) = self.looking.as_ref().and_then(|l| l.try_recv().ok()) {
            self.seen = Some(seen);
            self.looking = None;
        }
        const PAGES: [(Page, &str); 2] = [(Page::Protection, "Koruma"), (Page::Network, "Ağa açık programlar")];
        let (seen, asked) = (&self.seen, &mut self.question);
        self.session.frame(ui, "FoxAI Security", &PAGES, &mut self.page, |s, ui, page| match (seen, &s.report) {
            (_, Some(Err(e))) => {
                title(ui, "Durum okunamadı");
                ui.label(e);
            }
            (None, _) => {
                ui.spinner();
            }
            (Some(seen), _) => match page {
                Page::Protection => protection(s, ui, &seen.findings, asked),
                Page::Network => network(ui, &seen.listeners),
            },
        });
        let Some(fix) = self.question else { return };
        let text = match fix {
            Fix::Firewall => "Güvenlik duvarı şimdi ve her açılışta çalışır.",
            Fix::Zone => "Dışarıdan yalnızca SSH, yerel adlar ve DHCP'ye ulaşılabilir. KDE Connect ve yerel ağda oyun kurmak için Sistem Ayarları'ndan izin vermeniz gerekir.",
            Fix::Selinux => "Kuralları çiğneyen programlar bundan sonra engellenir. Uyarı kipinde kurulmuş bir servis durabilir.",
            Fix::Ssh => "Bu bilgisayara ağdan giriş yapılamaz. Şu anda uzaktan bağlıysanız yeni bağlantı kuramazsınız.",
        };
        match question(ui.ctx(), &format!("{}?", fix.label()), text, "Uygula") {
            Some(true) => {
                self.question = None;
                self.session.start(fix.label(), Ask::Protect(fix.name()));
            }
            Some(false) => self.question = None,
            None => {}
        }
    }
}

fn protection(s: &Session, ui: &mut Ui, findings: &[Finding], ask: &mut Option<Fix>) {
    let p = palette(ui);
    let count = |l: Level| findings.iter().filter(|f| f.level == l).count();
    title(
        ui,
        &match (count(Level::Bad), count(Level::Note) + count(Level::Unknown)) {
            (0, 0) => "Denetlenen her şey yerinde".to_string(),
            (0, n) => format!("Bilmeniz gereken {n} konu var"),
            (n, _) => format!("{n} koruma eksik"),
        },
    );
    quiet(ui, "Sistemin kendi bildirdiği durumdur. Virüs taraması yapılmaz.");
    ui.add_space(10.0);
    for f in findings {
        let (word, color) = match f.level {
            Level::Bad => ("Eksik", p.bad),
            Level::Note => ("Dikkat", p.fox),
            Level::Unknown => ("Bilinmiyor", p.quiet),
            Level::Good => ("Yerinde", p.blue),
        };
        ui.separator();
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(fix) = f.fix
                    && ui.add_enabled(s.job.is_none(), Button::new(fix.label())).clicked()
                {
                    *ask = Some(fix);
                }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(f.title).font(theme::strong(theme::BODY)));
                        ui.label(RichText::new(word).color(color));
                    });
                    ui.add(egui::Label::new(RichText::new(&f.text).color(p.quiet)).wrap());
                });
            });
        });
    }
}

fn network(ui: &mut Ui, listeners: &Result<Vec<Listener>, String>) {
    let p = palette(ui);
    title(ui, "Ağa açık programlar");
    quiet(ui, "Bu kapılar başka bilgisayarlardan gelen bağlantıları bekliyor. Güvenlik duvarı bir kısmını ayrıca engelleyebilir.");
    ui.add_space(10.0);
    match listeners {
        Err(e) => {
            ui.label(RichText::new(format!("Liste okunamadı: {e}")).color(p.bad));
        }
        Ok(list) if list.is_empty() => {
            ui.label("Ağdan bağlantı bekleyen program yok.");
        }
        Ok(list) => {
            ui.spacing_mut().interact_size.y = 22.0;
            egui::Grid::new("ports").num_columns(3).min_row_height(22.0).spacing([32.0, 6.0]).show(ui, |ui| {
                for head in ["Kapı", "Tür", "Program"] {
                    ui.label(RichText::new(head).color(p.quiet));
                }
                ui.end_row();
                for l in list {
                    ui.label(l.port.to_string());
                    ui.label(&l.protocol);
                    match &l.program {
                        Some(name) => ui.label(name),
                        None => ui.label(RichText::new("sistem servisi ya da başka kullanıcı").color(p.quiet)),
                    };
                    ui.end_row();
                }
            });
        }
    }
}

fn main() -> eframe::Result {
    foxai_ui::open("org.foxai.Security", "FoxAI Security", App::new)
}

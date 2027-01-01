//! FoxAI Storage: what fills the disk, and what can go without loss.

mod folders;
mod junk;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use eframe::egui::{self, Align, Button, Layout, Rect, RichText, Sense, Ui, vec2};
use foxai_ui::theme::{self, palette};
use foxai_ui::{Session, question, quiet, row, title};
use foxai_update_core::system::run;
use foxai_update_core::tidy::human;

use folders::Folders;
use junk::{Found, Kind};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Page {
    Free,
    Folders,
}

struct App {
    session: Session,
    page: Page,
    home: PathBuf,
    disk: Option<(u64, u64)>,
    found: Option<Vec<Found>>,
    looking: Option<Receiver<Vec<Found>>>,
    working: Option<Receiver<Result<String, String>>>,
    asked: Option<Kind>,
    folders: Folders,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> App {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let mut folders = Folders::new(home.clone());
        let asked = foxai_ui::folder_argument(&home);
        let page = if asked.is_some() { Page::Folders } else { Page::Free };
        folders.open(asked.unwrap_or_default());
        App {
            session: Session::new(cc),
            page,
            disk: None,
            found: None,
            looking: None,
            working: None,
            asked: None,
            folders,
            home,
        }
    }

    /// Measures away from the window's thread.
    fn look(&mut self) {
        self.disk = disk();
        let old_systems = match &self.session.report {
            Some(Ok(r)) => junk::old_systems(r.running.as_deref().unwrap_or_default()),
            _ => 0,
        };
        let (tell, told) = channel();
        self.looking = Some(told);
        let (home, ctx) = (self.home.clone(), self.session.ctx.clone());
        thread::spawn(move || {
            let _ = tell.send(junk::find(&home, old_systems));
            ctx.request_repaint();
        });
    }

    fn remove(&mut self, kind: Kind) {
        if let Some(ask) = kind.ask() {
            self.session.start(kind.doing(), ask);
            return;
        }
        let (tell, told) = channel();
        self.working = Some(told);
        self.session.notice = None;
        self.session.own = Some(kind.doing().into());
        let (home, ctx) = (self.home.clone(), self.session.ctx.clone());
        thread::spawn(move || {
            let _ = tell.send(junk::remove(kind, &home).map_err(|e| format!("{e:#}")));
            ctx.request_repaint();
        });
    }
}

/// Size and free space of the disk with the home folder.
fn disk() -> Option<(u64, u64)> {
    let out = run("df", &["--output=size,avail", "-B1", "/home"]).ok()?;
    let mut numbers = out.lines().nth(1)?.split_whitespace().map(|n| n.parse().ok());
    Some((numbers.next()??, numbers.next()??))
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        // Measuring reads many folders: once at the start and after each job,
        // not with each of the session's regular reports.
        if self.session.listen(ui) && (self.found.is_none() && self.looking.is_none() || self.session.notice.is_some()) {
            self.look();
        }
        if let Some(found) = self.looking.as_ref().and_then(|l| l.try_recv().ok()) {
            self.looking = None;
            self.found = Some(found);
        }
        if let Some(end) = self.working.as_ref().and_then(|w| w.try_recv().ok()) {
            self.working = None;
            self.session.own = None;
            self.session.notice = Some(match end {
                Ok(text) => (text, false),
                Err(e) => (e, true),
            });
            self.look();
        }
        const PAGES: [(Page, &str); 2] = [(Page::Free, "Yer aç"), (Page::Folders, "Klasör boyutları")];
        let (found, asked, folders, disk) = (&self.found, &mut self.asked, &mut self.folders, self.disk);
        let busy = self.working.is_some() || self.looking.is_some();
        self.session.frame(ui, "FoxAI Storage", &PAGES, &mut self.page, |s, ui, page| match page {
            Page::Free => free(s, ui, disk, found.as_deref(), busy, asked),
            Page::Folders => folders.show(ui),
        });
        let Some(kind) = self.asked else { return };
        if let Some(yes) = question(ui.ctx(), &format!("{}?", kind.action()), kind.warning(), kind.action()) {
            self.asked = None;
            if yes {
                self.remove(kind);
            }
        }
    }
}

fn free(s: &Session, ui: &mut Ui, disk: Option<(u64, u64)>, found: Option<&[Found]>, busy: bool, ask: &mut Option<Kind>) {
    let p = palette(ui);
    match disk {
        Some((total, free)) => {
            title(ui, &format!("{} boş", human(free)));
            bar(ui, 1.0 - free as f32 / total.max(1) as f32, 10.0);
            quiet(ui, format!("Diskin {} büyüklüğündeki bölümünden {} kullanılıyor.", human(total), human(total.saturating_sub(free))));
        }
        None => title(ui, "Diskteki yer"),
    }
    ui.add_space(6.0);
    let Some(found) = found else {
        ui.spinner();
        return;
    };
    for f in found {
        ui.separator();
        row(ui, |ui| {
            let may = !busy && s.job.is_none() && f.any();
            if ui.add_enabled(may, Button::new(f.kind.action())).clicked() {
                *ask = Some(f.kind);
            }
            ui.label(RichText::new(f.amount()).color(if f.any() { p.text } else { p.quiet }));
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(f.kind.name()).font(theme::strong(theme::BODY)));
                ui.add(egui::Label::new(RichText::new(f.kind.about()).color(p.quiet)).wrap());
            });
        });
    }
    ui.separator();
    quiet(ui, "Dosya geçmişi açıksa ev klasöründen sildikleriniz, onları tutan kayıtlar gidince gerçekten yer açar. Kayıtlar FoxAI Backup'tadır.");
}

/// A part of a whole, as a line.
pub fn bar(ui: &mut Ui, part: f32, height: f32) {
    let p = palette(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    ui.painter().rect_filled(rect, height / 2.0, p.line);
    let part = part.clamp(0.0, 1.0);
    if part > 0.0 {
        let full = Rect::from_min_size(rect.min, vec2((rect.width() * part).max(height), height));
        ui.painter().rect_filled(full, height / 2.0, p.blue);
    }
}

fn main() -> eframe::Result {
    foxai_ui::open("org.foxai.Storage", "FoxAI Storage", App::new)
}

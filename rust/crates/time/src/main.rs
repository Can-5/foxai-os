//! FoxAI Time: how long each program was in front. Counted by the dock only
//! when the user switched it on, and never sent anywhere.

use std::collections::BTreeMap;

use eframe::egui::{self, RichText, Sense, Ui, vec2};
use foxai_ui::theme::{self, palette};
use foxai_ui::{Session, choice, heading, main_button, question, quiet, switch, title};
use foxai_update_core::apps::{App as Program, data_folders, of_window, read_all};
use foxai_update_core::dock::Dock;
use foxai_update_core::history::still_there;
use foxai_update_core::usage::{self, Day};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Page {
    Look,
    Settings,
}

struct App {
    session: Session,
    page: Page,
    programs: Vec<Program>,
    /// The newest first, with their dates.
    days: Vec<(String, Day)>,
    /// How many days are added up.
    span: usize,
    dock: Dock,
    today: String,
    ask: bool,
    read_at: f64,
    front: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> App {
        let (shown, hidden) = read_all(&data_folders());
        let mut app = App {
            session: Session::alone(cc),
            page: Page::Look,
            programs: shown.into_iter().chain(hidden).collect(),
            days: vec![],
            span: 1,
            dock: Dock::load(),
            today: String::new(),
            ask: false,
            read_at: 0.0,
            front: true,
        };
        app.read();
        app
    }

    fn read(&mut self) {
        let folder = usage::folder();
        self.today = usage::today().unwrap_or_default();
        if let Err(e) = usage::forget_old(&folder, &self.today) {
            self.session.notice = Some((format!("Eski günler silinemedi: {e:#}"), true));
        }
        let mut days: Vec<_> = usage::days(&folder).into_iter().map(|d| (d.clone(), usage::read(&folder, &d))).collect();
        days.sort_by(|a, b| b.0.cmp(&a.0));
        self.days = days;
    }

    fn count(&mut self, on: bool) {
        self.dock = Dock { count: on, ..Dock::load() };
        let told = self.dock.save().and_then(|()| {
            let bus = zbus::blocking::Connection::session()?;
            bus.call_method(Some("org.foxai.Shell"), "/org/foxai/Shell", Some("org.foxai.Shell1"), "Reload", &())?;
            Ok(())
        });
        self.session.notice = told.err().map(|e| (format!("Kaydedildi, ama dock'a ulaşılamadı: {e:#}"), true));
    }
}

/// "2 sa 5 dk", or "40 sn" under a minute.
fn long(seconds: u64) -> String {
    match (seconds / 3600, seconds / 60 % 60) {
        (0, 0) => format!("{seconds} sn"),
        (0, m) => format!("{m} dk"),
        (h, 0) => format!("{h} sa"),
        (h, m) => format!("{h} sa {m} dk"),
    }
}

fn sum(days: &[(String, Day)]) -> Vec<(String, u64)> {
    let mut all: BTreeMap<&str, u64> = BTreeMap::new();
    for (app, s) in days.iter().flat_map(|(_, d)| d) {
        let place = all.entry(app).or_default();
        *place = place.saturating_add(*s);
    }
    let mut all: Vec<_> = all.into_iter().filter(|a| a.1 > 0).map(|(a, s)| (a.to_string(), s)).collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    all
}

/// "2027-01-05" as "05.01".
fn short(date: &str) -> String {
    let mut parts = date.split('-').skip(1);
    match (parts.next(), parts.next()) {
        (Some(m), Some(d)) => format!("{d}.{m}"),
        _ => date.into(),
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.session.listen(ui);
        let now = ui.input(|i| i.time);
        // The dock writes every five minutes.
        let front = ui.input(|i| i.viewport().focused).unwrap_or(true);
        let back = front && !std::mem::replace(&mut self.front, front);
        if back || now - self.read_at > 30.0 {
            self.read_at = now;
            self.read();
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(30));
        let (mut turn, mut ask) = (None, false);
        let (programs, days, span, on, today) = (&self.programs, &self.days, &mut self.span, self.dock.count, &self.today);
        const PAGES: [(Page, &str); 2] = [(Page::Look, "Süreler"), (Page::Settings, "Sayım ve gizlilik")];
        self.session.frame(ui, "FoxAI Time", &PAGES, &mut self.page, |_, ui, page| match page {
            Page::Look => look_page(ui, programs, days, span, on, today, &mut turn),
            Page::Settings => settings_page(ui, on, days.len(), &mut turn, &mut ask),
        });
        self.ask |= ask;
        if let Some(on) = turn {
            self.count(on);
        }
        if self.ask && let Some(yes) = question(ui.ctx(), "Bütün süreler silinsin mi?", &format!("Son 30 günün kaydı silinir.{}", still_there()), "Sil") {
            self.ask = false;
            if yes {
                // The dock holds the last minutes. Without a dock nothing is counted.
                if let Ok(bus) = zbus::blocking::Connection::session() {
                    let _ = bus.call_method(Some("org.foxai.Shell"), "/org/foxai/Shell", Some("org.foxai.Shell1"), "ForgetTimes", &());
                }
                let end = usage::forget(&usage::folder());
                self.session.notice = Some(end.map_or_else(|e| (format!("Silinemedi: {e:#}"), true), |()| ("Bütün süreler silindi".into(), false)));
                self.read();
            }
        }
    }
}

fn look_page(ui: &mut Ui, programs: &[Program], days: &[(String, Day)], span: &mut usize, on: bool, today: &str, turn: &mut Option<bool>) {
    let p = palette(ui);
    title(ui, "Süreler");
    if !on && days.is_empty() {
        quiet(ui, "Hangi programda ne kadar kaldığınızı gösterir. Siz açana kadar hiçbir şey sayılmaz; yalnızca programın adı ve süresi bu bilgisayarda tutulur.");
        ui.add_space(8.0);
        if main_button(ui, "Saymaya başla", true).clicked() {
            *turn = Some(true);
        }
        return;
    }
    if let Some(s) = choice(ui, Some(*span), &[(1, "Bugün"), (7, "7 gün"), (30, "30 gün")]) {
        *span = s;
    }
    // Days on which nothing was counted have no file, so look at the date.
    let from = first_day(today, *span);
    let chosen = &days[..days.iter().position(|(d, _)| *d < from).unwrap_or(days.len())];
    let all = sum(chosen);
    let whole: u64 = all.iter().map(|a| a.1).sum();
    ui.add_space(10.0);
    ui.label(RichText::new(long(whole)).font(theme::strong(34.0)));
    quiet(ui, if on { "ekran başında" } else { "ekran başında, sayım şu an kapalı" });
    if *span > 1 && chosen.len() > 1 {
        ui.add_space(8.0);
        bars(ui, chosen);
    }
    heading(ui, "Programlar");
    if all.is_empty() {
        quiet(ui, "Bu süre için kayıt yok. İlk kayıt beş dakika içinde yazılır.");
    }
    let most = all.first().map_or(1, |a| a.1.max(1));
    for (id, seconds) in all.iter().take(20) {
        let name = if id == usage::OTHER { "Başka programlar" } else { of_window(programs, id).map_or(id.as_str(), |a| a.name.as_str()) };
        ui.horizontal(|ui| {
            let left = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_ui_with_layout(vec2(190.0, 22.0), left, |ui| {
                ui.set_width(190.0);
                ui.add(egui::Label::new(name).truncate());
            });
            let width = (ui.available_width() - 100.0).max(40.0);
            let (rect, _) = ui.allocate_exact_size(vec2(width, 10.0), Sense::hover());
            ui.painter().rect_filled(rect, 3.0, p.field);
            let part = (width * *seconds as f32 / most as f32).max(3.0);
            ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, vec2(part, 10.0)), 3.0, p.blue);
            ui.label(RichText::new(long(*seconds)).color(p.quiet));
        });
    }
}

fn first_day(today: &str, span: usize) -> String {
    let back = format!("{today} -{} day", span.saturating_sub(1));
    foxai_update_core::system::run("date", &["-d", &back, "+%F"]).map_or_else(|_| today.into(), |d| d.trim().into())
}

fn bars(ui: &mut Ui, days: &[(String, Day)]) {
    let p = palette(ui);
    let high = 110.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().min(680.0), high + 20.0), Sense::hover());
    let sums: Vec<u64> = days.iter().map(|(_, d)| d.values().sum()).collect();
    let most = sums.iter().copied().max().unwrap_or(1).max(1);
    let step = rect.width() / days.len() as f32;
    for (i, ((date, _), s)) in days.iter().zip(&sums).rev().enumerate() {
        let x = rect.left() + step * i as f32;
        let h = (high * *s as f32 / most as f32).max(2.0);
        let bar = egui::Rect::from_min_max(egui::pos2(x + step * 0.15, rect.top() + high - h), egui::pos2(x + step * 0.85, rect.top() + high));
        ui.painter().rect_filled(bar, 2.0, p.blue);
        let whole = egui::Rect::from_min_size(egui::pos2(x, rect.top()), vec2(step, high));
        ui.interact(whole, ui.scope_id().with(date), Sense::hover()).on_hover_text(format!("{}: {}", short(date), long(*s)));
        if days.len() <= 10 || i % 5 == 0 {
            ui.painter().text(egui::pos2(bar.center().x, rect.bottom()), egui::Align2::CENTER_BOTTOM, short(date), egui::FontId::proportional(12.0), p.quiet);
        }
    }
}

fn settings_page(ui: &mut Ui, on: bool, days: usize, turn: &mut Option<bool>, ask: &mut bool) {
    title(ui, "Sayım ve gizlilik");
    ui.add_space(6.0);
    ui.separator();
    if switch(ui, on, true, "Süreleri say", "Öndeki programın süresi sayılır. Üç dakika dokunulmayınca ve ekran kilitliyken sayım durur.") {
        *turn = Some(!on);
    }
    ui.separator();
    heading(ui, "Ne tutulur");
    ui.label("Programın adı, gün ve saniye. Pencere başlığı, site adresi ve yazdıklarınız tutulmaz.");
    ui.label(format!("Kayıt yalnızca sizin okuyabildiğiniz {} klasöründedir, {} gün sonra kendiliğinden silinir.", usage::folder().display(), usage::KEEP));
    quiet(ui, still_there().trim_start());
    ui.add_space(10.0);
    if ui.add_enabled(days > 0, egui::Button::new("Bütün süreleri sil")).clicked() {
        *ask = true;
    }
}

fn main() -> eframe::Result {
    foxai_ui::open("org.foxai.Time", "FoxAI Time", App::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_well() {
        assert_eq!([long(5), long(300), long(3600), long(7500)], ["5 sn", "5 dk", "1 sa", "2 sa 5 dk"]);
        assert_eq!(short("2027-01-05"), "05.01");
    }

    #[test]
    fn days_are_added_up() {
        let day = |a: u64, b: u64| Day::from([("a".into(), a), ("b".into(), b)]);
        let all = sum(&[("2".into(), day(1, 5)), ("1".into(), day(u64::MAX, 5))]);
        assert_eq!(all, [("a".to_string(), u64::MAX), ("b".into(), 10)]);
    }

    #[test]
    fn a_week_has_seven_days() {
        assert_eq!(first_day("2027-01-03", 7), "2026-12-28");
        assert_eq!(first_day("2027-01-03", 1), "2027-01-03");
    }
}

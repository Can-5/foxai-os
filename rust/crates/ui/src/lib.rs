//! What the windows of FoxAI OS share: look, the talk with the update
//! service, and the frame around the pages.

pub mod bus;
pub mod theme;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Button, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, vec2};
use foxai_update_core::report::Report;

use bus::{Ask, Bus, Tell};
use theme::palette;

/// Opens a window and stays in it until it is closed.
pub fn open<A: eframe::App + 'static>(
    app_id: &str,
    title: &str,
    make: impl FnOnce(&eframe::CreationContext<'_>) -> A + 'static,
) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id(app_id)
            .with_title(title)
            .with_inner_size([940.0, 660.0])
            .with_min_inner_size([640.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(title, options, Box::new(|cc| Ok(Box::new(make(cc)))))
}

/// "30 Aralık 14.05" in local time.
pub fn day(seconds: u64) -> String {
    foxai_update_core::system::run("date", &["-d", &format!("@{seconds}"), "+%-d %m %H.%M"])
        .ok()
        .and_then(|t| {
            const MONTHS: [&str; 12] = [
                "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül",
                "Ekim", "Kasım", "Aralık",
            ];
            let mut parts = t.split_whitespace();
            let (d, m, h) = (parts.next()?, parts.next()?, parts.next()?);
            let month = MONTHS.get(m.parse::<usize>().ok()?.checked_sub(1)?)?;
            Some(format!("{d} {month} {h}"))
        })
        .unwrap_or_default()
}

/// The update service as one window sees it.
pub struct Session {
    /// For threads that have news.
    pub ctx: egui::Context,
    pub bus: Bus,
    pub report: Option<Result<Report, String>>,
    /// What is being done, while something is.
    pub job: Option<String>,
    /// Work of the window itself, which the service knows nothing of.
    pub own: Option<String>,
    /// How the last job ended, and whether that was bad.
    pub notice: Option<(String, bool)>,
    /// Times are formatted once.
    days: HashMap<u64, String>,
    read: Instant,
}

impl Session {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Session {
        theme::install(&cc.egui_ctx);
        theme::follow_desktop(cc.egui_ctx.clone());
        let bus = Bus::start(cc.egui_ctx.clone());
        bus.ask(Ask::Report);
        Session { ctx: cc.egui_ctx.clone(), bus, report: None, job: None, own: None, notice: None, days: HashMap::new(), read: Instant::now() }
    }

    pub fn day(&mut self, seconds: u64) -> String {
        self.days.entry(seconds).or_insert_with(|| day(seconds)).clone()
    }

    pub fn start(&mut self, what: &str, ask: Ask) {
        self.job = Some(what.into());
        self.notice = None;
        self.bus.ask(ask);
    }

    pub fn restart(&self) {
        self.bus.ask(Ask::Restart);
    }

    /// Takes in what happened. True when a new report arrived.
    pub fn listen(&mut self, ui: &Ui) -> bool {
        let mut fresh = false;
        while let Ok(tell) = self.bus.tell.try_recv() {
            match tell {
                Tell::Report(r) => {
                    self.report = Some(*r);
                    fresh = true;
                }
                Tell::Started => {}
                Tell::Progress(line) => self.job = Some(line),
                Tell::Finished(error) => {
                    // The last line of a job is its result.
                    let last = self.job.take();
                    self.notice = if error.is_empty() { last.map(|l| (l, false)) } else { Some((error, true)) };
                    self.bus.ask(Ask::Report);
                }
                Tell::Gone => {
                    // It also leaves when it has nothing to do.
                    if self.job.take().is_some() {
                        let text = "Güncelleme servisi yarıda durdu. Çalışan sistem değişmedi, yeniden deneyebilirsiniz.";
                        self.notice = Some((text.into(), true));
                        self.bus.ask(Ask::Report);
                    }
                }
                Tell::Refused(why) => {
                    self.job = None;
                    self.notice = Some((why, true));
                }
            }
        }
        // Another program, or the timer, may have changed something.
        if self.job.is_none() && ui.input(|i| i.focused) && self.read.elapsed() > Duration::from_secs(20) {
            self.read = Instant::now();
            self.bus.ask(Ask::Report);
        }
        fresh
    }

    /// What goes on or went wrong, on every page in the same place.
    fn strip(&mut self, ui: &mut Ui) {
        let p = palette(ui);
        ui.horizontal(|ui| {
            if let Some(job) = self.job.as_ref().or(self.own.as_ref()) {
                ui.add(egui::Spinner::new().size(16.0).color(p.fox));
                ui.add(egui::Label::new(job).truncate());
                return;
            }
            let mut close = false;
            if let Some((text, bad)) = &self.notice {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = ui.button("Kapat").clicked();
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let color = if *bad { p.bad } else { p.text };
                        ui.add(egui::Label::new(RichText::new(text).color(color)).truncate())
                            .on_hover_text(text);
                    });
                });
            }
            if close {
                self.notice = None;
            }
        });
    }

    /// The window: names of the pages on the left, the chosen one beside them.
    pub fn frame<P: Copy + PartialEq + std::hash::Hash + std::fmt::Debug>(
        &mut self,
        ui: &mut Ui,
        name: &str,
        pages: &[(P, &str)],
        page: &mut P,
        show: impl FnOnce(&mut Session, &mut Ui, P),
    ) {
        let p = palette(ui);
        egui::Panel::left("rail")
            .exact_size(212.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(p.rail).inner_margin(Margin { left: 14, right: 14, top: 20, bottom: 14 }))
            .show(ui, |ui| {
                ui.label(RichText::new(name).font(theme::strong(theme::HEADING)));
                ui.add_space(14.0);
                for (this, name) in pages {
                    if rail_item(ui, name, *page == *this) {
                        *page = *this;
                    }
                }
            });
        if self.job.is_some() || self.own.is_some() || self.notice.is_some() {
            egui::Panel::bottom("strip")
                .frame(Frame::new().fill(p.rail).inner_margin(Margin::symmetric(24, 8)))
                .show(ui, |ui| self.strip(ui));
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.ground).inner_margin(Margin { left: 28, right: 20, top: 22, bottom: 0 }))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt(*page).show(ui, |ui| {
                    ui.set_max_width((ui.available_width() - 8.0).min(860.0));
                    show(self, ui, *page);
                    ui.add_space(24.0);
                });
            });
    }
}

fn rail_item(ui: &mut Ui, name: &str, chosen: bool) -> bool {
    let p = palette(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, chosen, name));
    if chosen || r.hovered() {
        ui.painter().rect_filled(rect, 5.0, if chosen { p.field } else { p.line.gamma_multiply(0.4) });
    }
    if r.has_focus() {
        ui.painter().rect_stroke(rect, 5.0, Stroke::new(2.0, p.blue), egui::StrokeKind::Inside);
    }
    let font = if chosen { theme::strong(theme::BODY) } else { egui::FontId::proportional(theme::BODY) };
    ui.painter().text(rect.left_center() + vec2(12.0, 0.0), egui::Align2::LEFT_CENTER, name, font, p.text);
    r.clicked()
}

/// Asked before something that cannot simply be clicked away.
pub fn question(ctx: &egui::Context, title: &str, text: &str, yes: &str) -> Option<bool> {
    let mut answer = None;
    let modal = egui::Modal::new(egui::Id::unique("question")).frame(Frame::window(&ctx.global_style())).show(ctx, |ui| {
        ui.set_width(400.0);
        ui.label(RichText::new(title).font(theme::strong(theme::HEADING)));
        ui.label(text);
        ui.add_space(8.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if main_button(ui, yes, true).clicked() {
                answer = Some(true);
            }
            if ui.button("Vazgeç").clicked() {
                answer = Some(false);
            }
        });
    });
    if modal.should_close() {
        answer = answer.or(Some(false));
    }
    answer
}

pub const RESTART: (&str, &str, &str) = (
    "Bilgisayar yeniden başlatılsın mı?",
    "Açık dosyalarınızı kaydedin. Hazır bir güncelleme varsa denenir, sağlıklı açılmazsa bu sisteme kendiliğinden dönülür.",
    "Yeniden başlat",
);

/// One line of a list, filled from the right: first the button, last the name,
/// which takes what is left. Only as high as its content.
pub fn row(ui: &mut Ui, show: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), show));
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::strong(theme::TITLE)));
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(18.0);
    ui.label(RichText::new(text).font(theme::strong(theme::HEADING)));
}

pub fn quiet(ui: &mut Ui, text: impl Into<String>) {
    let p = palette(ui);
    ui.label(RichText::new(text).color(p.quiet));
}

pub fn main_button(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    let p = palette(ui);
    let label = RichText::new(text).font(theme::strong(theme::BODY)).color(p.on_blue);
    ui.add_enabled(enabled, Button::new(label).fill(p.blue).stroke(Stroke::NONE))
}

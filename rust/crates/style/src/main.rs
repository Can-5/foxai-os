//! FoxAI Style: the desktop in the user's own colours, sizes and habits.

mod paper;

use std::path::PathBuf;

use eframe::egui::{self, Button, Color32, RichText, Sense, Stroke, Ui, pos2, vec2};
use foxai_ui::theme::{self, palette, rgb};
use foxai_ui::{Session, Worker, choice, heading, main_button, question, quiet, row, switch, title};
use foxai_update_core::color::{Rgb, readable, text_on};
use foxai_update_core::dock::{Dock, ICONS};
use foxai_update_core::look::{self, ACCENTS as COLORS, Kept, Look, Tone};
use foxai_update_core::panel;
use foxai_update_core::system::run;

use paper::{FORMS, Form, HIGH, Picture, WIDE};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Page {
    Color,
    Paper,
    Dock,
    Windows,
    Kept,
}

struct App {
    session: Session,
    worker: Worker,
    page: Page,
    now: Look,
    desk: Dock,
    custom: [u8; 3],
    form: Form,
    kept: Kept,
    name: String,
    asked: Option<String>,
    hours: String,
    front: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> App {
        let mut session = Session::alone(cc);
        let now = Look::now();
        let (kept, told) = look::kept();
        session.notice = told.map(|t| (t, true));
        let c = now.accent.unwrap_or(COLORS[0].0);
        App {
            worker: Worker::new(cc.egui_ctx.clone()),
            session,
            page: Page::Color,
            custom: [(c >> 16) as u8, (c >> 8) as u8, c as u8],
            now,
            desk: Dock::load(),
            form: Form::Trail,
            kept,
            name: String::new(),
            asked: None,
            hours: look::hours(),
            front: true,
        }
    }

    fn change(&mut self, to: Look) {
        let old = std::mem::replace(&mut self.now, to.clone());
        self.worker.start(&mut self.session, "Görünüm değiştiriliyor", move || to.apply(&old).map(|()| String::new()));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.session.listen(ui);
        if self.worker.listen(&mut self.session) && !self.worker.busy() {
            // What really is set now, also when a step failed.
            // Plasma writes the wallpaper down only after a while.
            let paper = self.now.paper.take();
            self.now = Look::now();
            self.now.paper = paper.or(self.now.paper.take());
            self.desk = Dock::load();
        }
        // Back from System Settings, where the same things can be changed.
        let front = ui.input(|i| i.viewport().focused).unwrap_or(true);
        if front && !std::mem::replace(&mut self.front, front) && !self.worker.busy() {
            self.now = Look::now();
            self.desk = Dock::load();
            self.hours = look::hours();
        }
        self.front = front;
        const PAGES: [(Page, &str); 5] = [
            (Page::Color, "Tema ve renk"), (Page::Paper, "Duvar kâğıdı"), (Page::Dock, "Masaüstü"),
            (Page::Windows, "Pencere ve yazı"), (Page::Kept, "Görünümlerim"),
        ];
        let mut wish = self.now.clone();
        let (mut act, mut desk) = (None, self.desk);
        let (now, hours, custom, form, kept, name, asked) = (&self.now, &self.hours, &mut self.custom, &mut self.form, &mut self.kept, &mut self.name, &mut self.asked);
        self.session.frame(ui, "FoxAI Style", &PAGES, &mut self.page, |s, ui, page| match page {
            Page::Color => act = color_page(ui, &mut wish, custom, hours),
            Page::Paper => act = paper_page(ui, now, form),
            Page::Dock => dock_page(ui, &mut wish, &mut desk),
            Page::Windows => windows_page(ui, &mut wish),
            Page::Kept => kept_page(s, ui, now, &mut wish, kept, name, asked),
        });
        if let Some(Act::Paper(form, color)) = act {
            let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
            let data = data.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
            match paper::write(&data, form, color) {
                Ok(at) => wish.paper = Some(at.to_string_lossy().into_owned()),
                Err(e) => self.session.notice = Some((format!("Duvar kâğıdı yazılamadı: {e:#}"), true)),
            }
        }
        if let Some(Act::Open(settings)) = act
            && let Err(e) = run("systemd-run", &["--user", "--quiet", "--collect", "systemsettings", settings])
        {
            self.session.notice = Some((format!("Sistem Ayarları açılamadı: {e:#}"), true));
        }
        if desk != self.desk {
            let old = std::mem::replace(&mut self.desk, desk);
            self.worker.start(&mut self.session, "Masaüstü değiştiriliyor", move || panel::change(desk, old).map(|()| String::new()));
        }
        if wish != self.now {
            self.change(wish);
        }
        let Some(gone) = self.asked.clone() else { return };
        if let Some(yes) = question(ui.ctx(), &format!("\"{gone}\" silinsin mi?"), "Yalnızca kaydı silinir, masaüstünüz olduğu gibi kalır.", "Sil") {
            self.asked = None;
            if yes {
                self.kept.retain(|(n, _)| *n != gone);
                if let Err(e) = look::save(&self.kept) {
                    self.session.notice = Some((format!("{e:#}"), true));
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Act {
    Paper(Form, Rgb),
    Open(&'static str),
}

/// A small desktop, as it would look.
fn preview(ui: &mut Ui, dark: bool, accent: Rgb, width: f32) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(width, width * 0.6), Sense::click());
    small_desktop(&ui.painter_at(rect), rect, dark, accent);
    r
}

fn small_desktop(painter: &egui::Painter, rect: egui::Rect, dark: bool, accent: Rgb) {
    picture(painter, rect, &paper::draw(Form::Trail, accent, dark));
    let (ground, side, text) = if dark { (0x1B222B, 0x151B22, 0xA3B1BF) } else { (0xFFFFFF, 0xE9EFF5, 0x546373) };
    let blue = readable(accent, ground);
    let w = egui::Rect::from_min_size(rect.min + vec2(rect.width() * 0.16, rect.height() * 0.16), vec2(rect.width() * 0.68, rect.height() * 0.56));
    painter.rect_filled(w, 5.0, rgb(ground));
    painter.rect_filled(egui::Rect::from_min_size(w.min, vec2(w.width() * 0.28, w.height())), 5.0, rgb(side));
    for (i, part) in [0.5, 0.42, 0.34].into_iter().enumerate() {
        let at = w.min + vec2(w.width() * 0.36, 12.0 + i as f32 * 9.0);
        painter.rect_filled(egui::Rect::from_min_size(at, vec2(w.width() * part, 3.0)), 1.5, rgb(text));
    }
    let button = egui::Rect::from_min_size(w.max - vec2(w.width() * 0.3 + 6.0, 17.0), vec2(w.width() * 0.3, 11.0));
    painter.rect_filled(button, 3.0, rgb(blue));
    let dock = egui::Rect::from_center_size(pos2(rect.center().x, rect.bottom() - 9.0), vec2(rect.width() * 0.4, 9.0));
    painter.rect_filled(dock, 3.0, rgb(side));
}

fn picture(painter: &egui::Painter, rect: egui::Rect, p: &Picture) {
    painter.rect_filled(rect, 0.0, rgb(p.ground));
    let place = |(x, y): (f32, f32)| rect.min + vec2(x / WIDE * rect.width(), y / HIGH * rect.height());
    for l in &p.lines {
        let points: Vec<_> = l.points.iter().map(|q| place(*q)).collect();
        if l.filled {
            // Strips, because a hill is not convex.
            for pair in points.windows(2) {
                let strip = vec![pair[0], pair[1], pos2(pair[1].x, rect.bottom()), pos2(pair[0].x, rect.bottom())];
                painter.add(egui::Shape::convex_polygon(strip, rgb(l.color), Stroke::new(0.5, rgb(l.color))));
            }
        } else {
            let width = if l.strong { rect.width() / 210.0 } else { rect.width() / 640.0 };
            painter.add(egui::Shape::line(points, Stroke::new(width.max(0.6), rgb(l.color))));
        }
    }
}

fn frame(ui: &Ui, r: &egui::Response, on: bool) {
    let p = palette(ui);
    let stroke = if on { Stroke::new(3.0, p.blue) } else if r.has_focus() { Stroke::new(2.0, p.text) } else if r.hovered() { Stroke::new(1.5, p.quiet) } else { Stroke::new(1.0, p.line) };
    ui.painter().rect_stroke(r.rect.expand(2.0), 4.0, stroke, egui::StrokeKind::Outside);
}

fn color_page(ui: &mut Ui, wish: &mut Look, custom: &mut [u8; 3], hours: &str) -> Option<Act> {
    let mut act = None;
    title(ui, "Tema ve renk");
    quiet(ui, "Bütün masaüstünde ve uygulamalarda hemen geçerli olur.");
    ui.add_space(10.0);
    let accent = wish.accent.unwrap_or(COLORS[0].0);
    // Three side by side, also in a narrow window or with large text.
    let wide = ((ui.available_width() - 2.0 * 18.0) / 3.0).clamp(90.0, 200.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = vec2(18.0, 12.0);
        for (tone, name) in [(Tone::Light, "Açık"), (Tone::Dark, "Koyu"), (Tone::Auto, "Gündüz açık, gece koyu")] {
            ui.vertical(|ui| {
                ui.set_width(wide);
                let r = preview(ui, tone == Tone::Dark, accent, wide);
                if tone == Tone::Auto {
                    let half = egui::Rect::from_min_max(pos2(r.rect.center().x, r.rect.top()), r.rect.max);
                    small_desktop(&ui.painter_at(half), r.rect, true, accent);
                }
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, wish.tone == tone, name));
                frame(ui, &r, wish.tone == tone);
                if r.clicked() {
                    wish.tone = tone;
                }
                ui.add_space(4.0);
                ui.add(egui::Label::new(name).wrap());
            });
        }
    });
    if wish.tone == Tone::Auto {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            quiet(ui, format!("{hours}. Bilgisayar o sırada kullanılıyorsa biraz bekler."));
            if ui.link("Saatleri değiştir").on_hover_text("Sistem Ayarları'nda açılır").clicked() {
                act = Some(Act::Open("kcm_nighttime"));
            }
        });
    }
    heading(ui, "Vurgu rengi");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
        for (color, name) in COLORS {
            let (rect, r) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
            let on = wish.accent == Some(color);
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
            ui.painter().circle_filled(rect.center(), 15.0, rgb(color));
            if on || r.hovered() || r.has_focus() {
                ui.painter().circle_stroke(rect.center(), 17.5, Stroke::new(if on { 2.5 } else { 1.5 }, palette(ui).text));
            }
            if on {
                let c = rect.center();
                let tick = vec![c + vec2(-5.0, 0.5), c + vec2(-1.5, 4.0), c + vec2(5.5, -4.0)];
                ui.painter().add(egui::Shape::line(tick, Stroke::new(2.5, rgb(text_on(color)))));
            }
            if r.on_hover_text(name).clicked() {
                wish.accent = Some(color);
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label("Kendi rengim");
        ui.color_edit_button_srgb(custom);
        let color = custom.iter().fold(0, |all, c| (all << 8) | u32::from(*c));
        if ui.add_enabled(wish.accent != Some(color), Button::new("Bu rengi kullan")).clicked() {
            wish.accent = Some(color);
        }
        if ui.add_enabled(wish.accent.is_some(), Button::new("Temanın rengine dön")).clicked() {
            wish.accent = None;
        }
    });
    quiet(ui, "Okunması zor renkler yazılarda ve düğmelerde kendiliğinden koyulaştırılır ya da açılır.");
    act
}

fn paper_page(ui: &mut Ui, now: &Look, form: &mut Form) -> Option<Act> {
    let mut act = None;
    title(ui, "Duvar kâğıdı");
    quiet(ui, "Vurgu renginizle çizilir. Açık ve koyu hali birlikte gelir, temayla birlikte değişir. Kilit ekranında da görünür.");
    ui.add_space(8.0);
    let color = now.accent.unwrap_or(COLORS[0].0);
    let dark = ui.visuals().dark_mode;
    let width = ui.available_width().min(680.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, width * HIGH / WIDE), Sense::hover());
    picture(&ui.painter_at(rect), rect, &paper::draw(*form, color, dark));
    ui.add_space(4.0);
    if let Some(new) = choice(ui, Some(*form), &FORMS) {
        *form = new;
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if main_button(ui, "Duvar kâğıdı yap", true).clicked() {
            act = Some(Act::Paper(*form, color));
        }
        if ui.button("Kendi resmimi seç").on_hover_text("Sistem Ayarları'nda açılır").clicked() {
            act = Some(Act::Open("kcm_wallpaper"));
        }
    });
    act
}

fn dock_page(ui: &mut Ui, wish: &mut Look, desk: &mut Dock) {
    title(ui, "Masaüstü");
    for (on, name, about) in [
        (&mut desk.island, "Dynamic Island", "Üstte ortada duran küçük siyah ada: saat, çalan müzik, süren işler ve pil."),
        (&mut desk.home, "Başlangıç panosu", "Masaüstünde, pencerelerin arkasında duran FoxAI uygulamaları."),
        (&mut desk.shown, "Dock", "Altta duran program çubuğu. Kapatınca başlat menüsü ve görev çubuğu üstteki panele gelir."),
    ] {
        if switch(ui, *on, true, name, about) {
            *on = !*on;
        }
        ui.separator();
    }
    heading(ui, "Simge boyutu");
    if let Some(icon) = choice(ui, Some(wish.icon), &ICONS) {
        wish.icon = icon;
    }
    ui.add_space(14.0);
    ui.separator();
    if switch(ui, wish.hide, true, "Kendiliğinden gizle", "Fare ekranın alt kenarına gelince çıkar, pencereler bütün ekranı kullanır.") {
        wish.hide = !wish.hide;
    }
    ui.separator();
    if switch(ui, wish.everywhere, true, "Bütün ekranlarda göster", "Kapalıyken yalnızca birinci ekranda durur.") {
        wish.everywhere = !wish.everywhere;
    }
    ui.separator();
    quiet(ui, "Bir programı dock'ta tutmak için simgesine sağ tıklayın.");
}

fn windows_page(ui: &mut Ui, wish: &mut Look) {
    title(ui, "Pencere ve yazı");
    heading(ui, "Yazı boyutu");
    if let Some(t) = choice(ui, Some(wish.text), &[(9, "Küçük"), (10, "Normal"), (12, "Büyük"), (14, "Çok büyük")]) {
        wish.text = t;
    }
    quiet(ui, "Açık programların bir kısmı yeniden açılınca değişir.");
    heading(ui, "Fare işaretçisi");
    if let Some(t) = choice(ui, Some(wish.pointer), &[(24, "Normal"), (36, "Büyük"), (48, "Çok büyük")]) {
        wish.pointer = t;
    }
    heading(ui, "Animasyonlar");
    if let Some(t) = choice(ui, Some(wish.motion), &[(0, "Kapalı"), (50, "Hızlı"), (100, "Normal"), (150, "Yavaş")]) {
        wish.motion = t;
    }
    heading(ui, "Pencere düğmeleri");
    if let Some(t) = choice(ui, Some(wish.left), &[(false, "Sağda"), (true, "Solda")]) {
        wish.left = t;
    }
}

fn kept_page(s: &mut Session, ui: &mut Ui, now: &Look, wish: &mut Look, kept: &mut Kept, name: &mut String, asked: &mut Option<String>) {
    let p = palette(ui);
    title(ui, "Görünümlerim");
    quiet(ui, "Tema, renk, duvar kâğıdı, dock, yazı ve pencere ayarları tek bir adla saklanır.");
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let field = ui.add(egui::TextEdit::singleline(name).hint_text("Örneğin: Gece çalışması").desired_width(260.0).char_limit(40));
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if main_button(ui, "Şimdikini sakla", !name.trim().is_empty()).clicked() || (enter && !name.trim().is_empty()) {
            match look::keep(kept, name, now.clone()) {
                Ok(()) => name.clear(),
                Err(e) => s.notice = Some((format!("{e:#}"), true)),
            }
        }
    });
    if kept.is_empty() {
        ui.add_space(10.0);
        ui.label(RichText::new("Henüz saklanan görünüm yok. Masaüstünüz hoşunuza gittiğinde buraya bir ad yazın.").color(p.quiet));
    }
    for (name, look) in kept.iter() {
        ui.separator();
        row(ui, |ui| {
            if ui.button("Sil").clicked() {
                *asked = Some(name.clone());
            }
            if ui.button("Uygula").clicked() {
                *wish = look.clone();
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let (dot, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 10.0, look.accent.map_or(Color32::TRANSPARENT, rgb));
                ui.painter().circle_stroke(dot.center(), 10.0, Stroke::new(1.0, p.quiet));
                ui.add(egui::Label::new(RichText::new(name).font(theme::strong(theme::BODY))).truncate());
                quiet(ui, match look.tone {
                    Tone::Light => "açık",
                    Tone::Dark => "koyu",
                    Tone::Auto => "gündüz ve gece",
                });
            });
        });
    }
}

fn main() -> eframe::Result {
    foxai_ui::open("org.foxai.Style", "FoxAI Style", App::new)
}

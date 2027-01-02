//! The start board: what somebody sees on the desktop before a window is open.
//! Our own programs with a word on each, and the tools of the system below.

use foxai_update_core::apps::App;

use crate::paint::{Canvas, Fonts, Icons, Palette, Rect, Rgb};

/// Identifier, name on the board, what it is for.
type Entry = (&'static str, &'static str, &'static str);

const OWN: [Entry; 8] = [
    ("evrak", "Evrak", "Fatura, garanti, sözleşme"),
    ("tutanak", "Tutanak", "Ses kaydını yazıya döker"),
    ("kroki", "Kroki", "Evinin planını çiz, içinde gez"),
    ("io.github.can5.buyur", "Buyur", "Konuşarak ya da yazarak yaptır"),
    ("soundnest", "SoundNest", "Yağmur, dalga, şömine sesleri"),
    ("mechkeys-desktop", "MechKeys", "Mekanik klavye sesi"),
    ("textforge", "TextForge", "JSON, regex ve metin araçları"),
    ("tezgah", "Tezgâh", "Projeler ve derleme artıkları"),
];

const TOOLS: [Entry; 9] = [
    ("org.foxai.Hello", "Hello", "Güncellemeler ve eski sisteme dönüş"),
    ("io.github.can5.foxcenter", "Store", "Yeni programlar"),
    ("org.foxai.Backup", "Backup", "Silinen dosyalar ve yedek"),
    ("org.foxai.Security", "Security", "Güvenlik duvarı"),
    ("org.foxai.Privacy", "Privacy", "İzler ve izinler"),
    ("org.foxai.Style", "Style", "Renk, duvar kâğıdı, dock"),
    ("org.foxai.Storage", "Storage", "Diskte yer açma"),
    ("org.foxai.Driver", "Driver", "NVIDIA ve öteki sürücüler"),
    ("org.foxai.Time", "Time", "Hangi programda ne kadar"),
];

const SIDE: f32 = 272.0;
const PAD: f32 = 20.0;
const TILE: f32 = 66.0;
const FOOT: f32 = 104.0;
const HEAD: f32 = 46.0;
const NIGHT: Rgb = 0x14212E;
const SNOW: Rgb = 0xF2F5F8;
const MIST: Rgb = 0xA9B8C6;
const FOX: Rgb = 0xE8743B;
const LINES: Rgb = 0x4E8FC7;

#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    Start(&'static str),
    Search,
    /// The short tour for a new user, and no thanks.
    Tour,
    NoTour,
    Hide,
}

#[derive(Default)]
pub struct Board {
    pub greeting: String,
    pub date: String,
    /// The tour was neither taken nor refused.
    pub new: bool,
    pub update: bool,
    size: (u32, u32),
    tiles: Vec<(Entry, String)>,
    tools: Vec<(Entry, String)>,
    under: Option<Hit>,
}

pub fn greeting(hour: i8) -> &'static str {
    match hour {
        5..=11 => "Günaydın",
        12..=17 => "İyi günler",
        18..=22 => "İyi akşamlar",
        _ => "İyi geceler",
    }
}

fn there(all: &[Entry], apps: &[App]) -> Vec<(Entry, String)> {
    all.iter().filter_map(|e| apps.iter().find(|a| a.id == e.0).map(|a| (*e, a.icon.clone()))).collect()
}

impl Board {
    /// Takes what is installed and what fits between panel and dock.
    /// None: there is nothing to show, or no room for it.
    pub fn build(&mut self, apps: &[App], room: (u32, u32)) -> Option<(u32, u32)> {
        self.tiles = there(&OWN, apps);
        self.tools = there(&TOOLS, apps);
        if self.tiles.is_empty() {
            self.tiles = std::mem::take(&mut self.tools);
        }
        let (w, h) = (room.0.saturating_sub(64).min(900), room.1.saturating_sub(32));
        if self.tiles.is_empty() || w < 400 || h < 260 {
            return None;
        }
        self.size.0 = w;
        let full = |b: &Board| (HEAD + b.rows() as f32 * TILE + PAD + if b.tools.is_empty() { 0.0 } else { FOOT }) as u32;
        if full(self) > h {
            self.tools.clear();
        }
        while full(self) > h && self.tiles.len() > 2 {
            self.tiles.truncate((self.rows() - 1) * self.columns());
        }
        self.size.1 = full(self).max(260);
        Some(self.size)
    }

    fn side(&self) -> f32 {
        if self.size.0 >= 760 { SIDE } else { 0.0 }
    }

    fn columns(&self) -> usize {
        if self.size.0 as f32 - self.side() >= 480.0 { 2 } else { 1 }
    }

    fn rows(&self) -> usize {
        self.tiles.len().div_ceil(self.columns())
    }

    fn tile(&self, i: usize) -> Rect {
        let n = self.columns();
        let w = (self.size.0 as f32 - self.side() - 2.0 * PAD + 8.0) / n as f32;
        Rect::new(self.side() + PAD - 4.0 + (i % n) as f32 * w, HEAD + (i / n) as f32 * TILE, w - 4.0, TILE - 4.0)
    }

    fn tool(&self, i: usize) -> Rect {
        let w = (self.size.0 as f32 - self.side() - 2.0 * PAD + 8.0) / self.tools.len().max(1) as f32;
        Rect::new(self.side() + PAD - 4.0 + i as f32 * w, self.size.1 as f32 - FOOT + 14.0, w - 2.0, FOOT - 30.0)
    }

    fn hide(&self) -> Rect {
        Rect::new(self.size.0 as f32 - PAD - 52.0, 10.0, 60.0, 28.0)
    }

    /// From the lower edge of the dark side upwards.
    fn line(&self, n: u32) -> Rect {
        Rect::new(22.0, self.size.1 as f32 - 22.0 - 38.0 - n as f32 * 46.0, SIDE - 44.0, 38.0)
    }

    fn hits(&self) -> Vec<(Rect, Hit)> {
        let mut all = vec![(self.hide(), Hit::Hide)];
        if self.side() > 0.0 {
            all.push((self.line(0), Hit::Search));
            if self.new {
                let r = self.line(1);
                all.push((Rect::new(r.x, r.y, r.w - 84.0, r.h), Hit::Tour));
                all.push((Rect::new(r.x + r.w - 78.0, r.y, 78.0, r.h), Hit::NoTour));
            } else if self.update {
                all.push((self.line(1), Hit::Start("org.foxai.Hello")));
            }
        }
        all.extend(self.tiles.iter().enumerate().map(|(i, t)| (self.tile(i), Hit::Start(t.0.0))));
        all.extend(self.tools.iter().enumerate().map(|(i, t)| (self.tool(i), Hit::Start(t.0.0))));
        all
    }

    pub fn hit(&self, at: (f64, f64)) -> Option<Hit> {
        self.hits().into_iter().find(|(r, _)| r.has(at)).map(|(_, h)| h)
    }

    /// Whether the picture changes with it.
    pub fn point(&mut self, at: Option<(f64, f64)>) -> bool {
        let under = at.and_then(|at| self.hit(at));
        std::mem::replace(&mut self.under, under.clone()) != under
    }

    fn lit(&self, hit: &Hit) -> bool {
        self.under.as_ref() == Some(hit)
    }

    pub fn draw(&self, c: &mut Canvas, fonts: &Fonts, icons: &mut Icons, p: Palette) {
        let (w, h, side) = (self.size.0 as f32, self.size.1 as f32, self.side());
        c.fill(Rect::new(0.0, 0.0, w, h), 22.0, p.ground, 1.0);
        if side > 0.0 {
            self.draw_side(c, fonts, h);
        }
        c.outline(Rect::new(0.0, 0.0, w, h), 22.0, p.line, 1.0);

        c.text(fonts, "FoxAI uygulamaları", side + PAD + 4.0, 25.0, 12.0, true, p.text);
        let hide = self.hide();
        c.text_centered(fonts, "Gizle", hide.x + hide.w / 2.0, 24.0, 10.0, false, if self.lit(&Hit::Hide) { p.blue } else { p.quiet });
        for (i, ((id, name, about), icon)) in self.tiles.iter().enumerate() {
            let r = self.tile(i);
            if self.lit(&Hit::Start(id)) {
                c.fill(r, 12.0, p.field, 1.0);
            }
            let y = r.y + r.h / 2.0;
            c.icon(icons, icon, r.x + 10.0, y - 21.0, 42.0);
            let room = r.w - 72.0;
            c.text(fonts, name, r.x + 64.0, y - 9.5, 11.5, true, p.text);
            c.text(fonts, &fonts.fit(about, 10.0, false, room), r.x + 64.0, y + 10.0, 10.0, false, p.quiet);
        }
        if self.tools.is_empty() {
            return;
        }
        c.fill(Rect::new(side + PAD + 4.0, h - FOOT, w - side - 2.0 * PAD - 8.0, 1.0), 0.0, p.line, 1.0);
        for (i, ((id, name, _), icon)) in self.tools.iter().enumerate() {
            let r = self.tool(i);
            if self.lit(&Hit::Start(id)) {
                c.fill(r, 10.0, p.field, 1.0);
            }
            c.icon(icons, icon, r.x + r.w / 2.0 - 16.0, r.y + 9.0, 32.0);
            c.text_centered(fonts, &fonts.fit(name, 9.5, false, r.w), r.x + r.w / 2.0, r.y + 57.0, 9.5, false, p.text);
        }
    }

    fn draw_side(&self, c: &mut Canvas, fonts: &Fonts, h: f32) {
        c.fill(Rect::new(0.0, 0.0, SIDE, h), 22.0, NIGHT, 1.0);
        c.fill(Rect::new(SIDE - 22.0, 0.0, 22.0, h), 0.0, NIGHT, 1.0);
        c.text(fonts, &self.greeting, 22.0, 42.0, 21.0, true, SNOW);
        c.text(fonts, &self.date, 22.0, 72.0, 11.0, false, MIST);
        // The trail of the fox, which is also in the wallpaper.
        let low = if self.new || self.update { self.line(1).y } else { self.line(0).y } - 18.0;
        for i in 0..11 {
            let n = i as f32;
            let (from, to) = (low - 34.0 + n * 3.2, 104.0 + (low - 150.0).max(20.0) * (n / 10.0).powf(1.25) * 0.9);
            let fox = i == 4;
            c.sweep((0.0, from), (SIDE, to.min(from)), if fox { FOX } else { LINES }, if fox { 2.6 } else { 1.0 }, if fox { 1.0 } else { 0.5 });
        }
        if self.new {
            let r = self.line(1);
            let tour = Rect::new(r.x, r.y, r.w - 84.0, r.h);
            c.fill(tour, 10.0, if self.lit(&Hit::Tour) { 0xF58A55 } else { FOX }, 1.0);
            c.text_centered(fonts, "Kendine göre ayarla", tour.x + tour.w / 2.0, tour.y + tour.h / 2.0, 10.5, true, NIGHT);
            c.text_centered(fonts, "Gerek yok", r.x + r.w - 39.0, r.y + r.h / 2.0, 10.5, false, if self.lit(&Hit::NoTour) { SNOW } else { MIST });
        } else if self.update {
            let r = self.line(1);
            c.fill(r, 10.0, if self.lit(&Hit::Start("org.foxai.Hello")) { 0xF58A55 } else { FOX }, 1.0);
            c.text_centered(fonts, "Güncelleme hazır", r.x + r.w / 2.0, r.y + r.h / 2.0, 10.5, true, NIGHT);
        }
        let r = self.line(0);
        c.fill(r, 10.0, if self.lit(&Hit::Search) { 0x30455A } else { 0x223344 }, 1.0);
        c.ring((r.x + 20.0, r.y + 17.5), 5.5, MIST, 1.8);
        c.sweep((r.x + 24.0, r.y + 21.5), (r.x + 28.5, r.y + 26.0), MIST, 1.8, 1.0);
        c.text(fonts, "Program, dosya ya da işlem", r.x + 38.0, r.y + r.h / 2.0, 10.5, false, MIST);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<App> {
        OWN.iter().chain(&TOOLS).map(|e| App::own(e.0, e.1, vec![])).collect()
    }

    #[test]
    fn it_shows_only_what_is_installed() {
        let mut b = Board::default();
        assert_eq!(b.build(&[], (1920, 1000)), None);
        assert!(b.build(&all(), (1920, 1000)).is_some());
        assert_eq!((b.tiles.len(), b.tools.len()), (8, 9));
        // Without our programs the tools take their place.
        assert!(b.build(&all()[8..], (1920, 1000)).is_some());
        assert_eq!((b.tiles.len(), b.tools.len()), (9, 0));
    }

    #[test]
    fn everything_lies_inside_and_nothing_on_top_of_another() {
        for room in [(1280, 690), (1024, 660), (800, 500), (640, 400), (480, 700), (3840, 2000)] {
            for (new, update) in [(true, true), (false, true), (false, false)] {
                let mut b = Board { new, update, ..Board::default() };
                let (w, h) = b.build(&all(), room).unwrap();
                assert!(w <= room.0 && h <= room.1, "{room:?} {w}x{h}");
                let hits = b.hits();
                for (i, (r, hit)) in hits.iter().enumerate() {
                    assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= w as f32 && r.y + r.h <= h as f32, "{room:?} {hit:?} {r:?}");
                    let middle = (f64::from(r.x + r.w / 2.0), f64::from(r.y + r.h / 2.0));
                    assert_eq!(b.hit(middle).as_ref(), Some(hit));
                    for (o, _) in &hits[..i] {
                        assert!(r.x + r.w <= o.x + 0.1 || o.x + o.w <= r.x + 0.1 || r.y + r.h <= o.y + 0.1 || o.y + o.h <= r.y + 0.1, "{room:?} {r:?} {o:?}");
                    }
                }
            }
        }
        assert_eq!(Board::default().build(&all(), (400, 300)), None);
    }

    /// `FOXAI_PICTURE=/tmp/x cargo test -p foxai-shell picture` writes what it looks like.
    #[test]
    fn a_picture_of_it() {
        let Some(to) = std::env::var_os("FOXAI_PICTURE") else { return };
        let (apps, _) = foxai_update_core::apps::read_all(&foxai_update_core::apps::data_folders());
        let mut known = all();
        for k in &mut known {
            k.icon = apps.iter().find(|a| a.id.eq_ignore_ascii_case(&k.id)).map_or(k.id.clone(), |a| a.icon.clone());
        }
        let fonts = Fonts::load().unwrap();
        for (dark, new) in [(false, true), (true, false)] {
            let mut b = Board { new, greeting: greeting(14).into(), date: "2 Ocak Cumartesi".into(), ..Board::default() };
            let size = b.build(&known, (1280, 690)).unwrap();
            b.point(Some((400.0, 80.0)));
            let mut c = Canvas::new(size.0, size.1, 1).unwrap();
            let mut icons = Icons::new(&foxai_update_core::apps::data_folders(), dark);
            b.draw(&mut c, &fonts, &mut icons, crate::paint::palette(dark, None));
            c.map.save_png(std::path::Path::new(&to).join(format!("pano-{dark}.png"))).unwrap();
        }
    }
}

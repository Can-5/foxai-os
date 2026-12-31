//! What dock, launcher and menu show, and what lies under the pointer.

use wayland_protocols_plasma::plasma_window_management::client::org_kde_plasma_window::OrgKdePlasmaWindow;

use crate::apps::{self, App};
use crate::bus::Leave;
use crate::paint::{Canvas, Fonts, Icons, Palette, Rect};
use crate::windows::Window;

/// Above the bar there is room for the name under the pointer.
pub const BAR_TOP: u32 = 38;
const BAR: u32 = 60;
const GAP: u32 = 8;
pub const DOCK_HEIGHT: u32 = BAR_TOP + BAR + GAP;
/// What maximised windows leave free.
pub const DOCK_ZONE: i32 = (BAR + GAP) as i32;
const ICON: f32 = 40.0;
const PAD: f32 = 10.0;

#[derive(Clone)]
pub enum Item {
    Launcher,
    App { id: String, name: String, icon: String, windows: Vec<usize>, pinned: bool, active: bool, calls: bool },
    /// A prepared update waits for a restart.
    Update,
}

#[derive(Default)]
pub struct Dock {
    pub items: Vec<Item>,
    pub width: u32,
    step: f32,
    hover: Option<usize>,
}

impl Dock {
    pub fn build(&mut self, apps: &[App], pins: &[String], windows: &[Window], update: bool, room: u32) {
        let mut items = vec![Item::Launcher];
        for pin in pins {
            if let Some(a) = apps.iter().find(|a| a.id == *pin) {
                items.push(Item::App {
                    id: a.id.clone(), name: a.name.clone(), icon: a.icon.clone(),
                    windows: vec![], pinned: true, active: false, calls: false,
                });
            }
        }
        for (i, w) in windows.iter().enumerate().filter(|(_, w)| w.shown()) {
            let app = apps::of_window(apps, &w.app_id);
            let key = app.map_or(w.app_id.as_str(), |a| a.id.as_str());
            let known = items.iter_mut().find_map(|item| match item {
                Item::App { id, windows, active, calls, .. } if id == key && !key.is_empty() => Some((windows, active, calls)),
                _ => None,
            });
            if let Some((list, active, calls)) = known {
                list.push(i);
                *active |= w.active();
                *calls |= w.wants_attention();
                continue;
            }
            items.push(Item::App {
                id: key.into(),
                name: app.map_or(&w.title, |a| &a.name).clone(),
                icon: app.map_or(&w.icon, |a| &a.icon).clone(),
                windows: vec![i],
                pinned: false,
                active: w.active(),
                calls: w.wants_attention(),
            });
        }
        if update {
            items.push(Item::Update);
        }
        self.items = items;
        // Many programs move closer together instead of leaving the screen.
        let count = self.items.len() as f32;
        self.step = ((room as f32 - 40.0 - 2.0 * PAD) / count).clamp(12.0, ICON + 12.0);
        self.width = (count * self.step + 2.0 * PAD).ceil() as u32;
        self.hover = self.hover.filter(|h| *h < self.items.len());
    }

    fn cell(&self, i: usize) -> Rect {
        Rect::new(PAD + i as f32 * self.step, BAR_TOP as f32, self.step, (BAR + GAP) as f32)
    }

    pub fn middle(&self, i: usize) -> f32 {
        let c = self.cell(i);
        c.x + c.w / 2.0
    }

    pub fn at(&self, at: (f64, f64)) -> Option<usize> {
        (0..self.items.len()).find(|i| self.cell(*i).has(at))
    }

    /// True when the picture changes.
    pub fn point(&mut self, at: Option<(f64, f64)>) -> bool {
        let now = at.and_then(|a| self.at(a));
        std::mem::replace(&mut self.hover, now) != now
    }

    pub fn draw(&self, c: &mut Canvas, fonts: &Fonts, icons: &mut Icons, p: Palette) {
        let bar = Rect::new(0.0, BAR_TOP as f32, self.width as f32, BAR as f32);
        c.fill(bar, 14.0, p.ground, 0.96);
        c.outline(bar, 14.0, p.line, 1.0);
        let size = (self.step - 8.0).clamp(8.0, ICON);
        for (i, item) in self.items.iter().enumerate() {
            let middle = self.middle(i);
            let place = Rect::new(middle - size / 2.0 - 4.0, bar.y + 6.0, size + 8.0, size + 8.0);
            let active = matches!(item, Item::App { active: true, .. });
            if self.hover == Some(i) || active {
                c.fill(place, 9.0, p.field, 1.0);
            }
            let (x, y) = (middle - size / 2.0, bar.y + 10.0 + (ICON - size) / 2.0);
            match item {
                Item::Launcher => {
                    // Nine dots: FoxAI Hello already wears the fox.
                    let (dot, gap) = (size * 0.17, size * 0.27);
                    for n in 0..9 {
                        let (dx, dy) = ((n % 3) as f32 - 1.0, (n / 3) as f32 - 1.0);
                        let color = if n == 4 { p.fox } else { p.text };
                        let at = Rect::new(middle + dx * gap - dot / 2.0, y + size / 2.0 + dy * gap - dot / 2.0, dot, dot);
                        c.fill(at, dot / 2.0, color, 1.0);
                    }
                }
                Item::Update => {
                    // The orange stop of FoxAI Hello's track.
                    let r = size * 0.32;
                    let ring = Rect::new(middle - r, y + size / 2.0 - r, 2.0 * r, 2.0 * r);
                    c.outline(ring, r, p.fox, 3.0);
                    c.fill(Rect::new(middle - r / 2.6, y + size / 2.0 - r / 2.6, r / 1.3, r / 1.3), r / 2.6, p.fox, 1.0);
                }
                Item::App { icon, windows, active, calls, .. } => {
                    c.icon(icons, icon, x, y, size);
                    let marks = windows.len().min(3) as f32;
                    let color = if *calls { p.fox } else if *active { p.blue } else { p.quiet };
                    for m in 0..windows.len().min(3) {
                        let mx = middle + (m as f32 - (marks - 1.0) / 2.0) * 8.0;
                        c.fill(Rect::new(mx - 2.5, bar.y + BAR as f32 - 6.5, 5.0, 3.0), 1.5, color, 1.0);
                    }
                }
            }
        }
        let Some((i, item)) = self.hover.and_then(|h| Some((h, self.items.get(h)?))) else { return };
        let name = match item {
            Item::Launcher => "Uygulamalar",
            Item::Update => "Güncelleme hazır",
            Item::App { name, .. } => name,
        };
        let name = fonts.fit(name, 13.0, false, self.width as f32 - 24.0);
        let w = fonts.width(&name, 13.0, false) + 20.0;
        let x = (self.middle(i) - w / 2.0).clamp(0.0, (self.width as f32 - w).max(0.0));
        c.fill(Rect::new(x, 4.0, w, 28.0), 7.0, p.ground, 0.97);
        c.outline(Rect::new(x, 4.0, w, 28.0), 7.0, p.line, 1.0);
        c.text(fonts, &name, x + 10.0, 18.0, 13.0, false, p.text);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    /// Index in the list of all applications.
    App(usize),
    Leave(Leave),
}

const TOP: f32 = 76.0;
const FOOT: f32 = 56.0;
const SIDE: f32 = 20.0;
const CELL: (f32, f32) = (112.0, 104.0);

pub fn launcher_size(screen: Option<(u32, u32)>) -> (u32, u32) {
    let (w, h) = screen.unwrap_or((1280, 720));
    (w.saturating_sub(32).clamp(320, 6 * 112 + 40), h.saturating_sub(160).clamp(300, 4 * 104 + 132))
}

pub fn columns(size: (u32, u32)) -> usize {
    (((size.0 as f32 - 2.0 * SIDE) / CELL.0) as usize).max(1)
}

pub fn rows(size: (u32, u32)) -> usize {
    (((size.1 as f32 - TOP - FOOT) / CELL.1) as usize).max(1)
}

/// The launcher: a search line over a grid of applications.
#[derive(Default)]
pub struct Grid {
    pub text: String,
    found: Vec<usize>,
    chosen: usize,
    first_row: usize,
    foot: Option<usize>,
}

impl Grid {
    pub fn open(apps: &[App]) -> Grid {
        Grid { found: apps::search(apps, ""), ..Grid::default() }
    }

    pub fn filter(&mut self, apps: &[App]) {
        self.found = apps::search(apps, &self.text);
        self.chosen = 0;
        self.first_row = 0;
    }

    pub fn chosen(&self) -> Option<usize> {
        self.found.get(self.chosen).copied()
    }

    pub fn step(&mut self, by: i32, size: (u32, u32)) {
        let last = self.found.len().saturating_sub(1) as i32;
        self.chosen = (self.chosen as i32 + by).clamp(0, last) as usize;
        let row = self.chosen / columns(size);
        self.first_row = self.first_row.clamp((row + 1).saturating_sub(rows(size)), row);
    }

    pub fn scroll(&mut self, by: i32, size: (u32, u32)) -> bool {
        let all = self.found.len().div_ceil(columns(size));
        let last = all.saturating_sub(rows(size)) as i32;
        let now = (self.first_row as i32 + by).clamp(0, last) as usize;
        std::mem::replace(&mut self.first_row, now) != now
    }

    fn left(size: (u32, u32)) -> f32 {
        (size.0 as f32 - columns(size) as f32 * CELL.0) / 2.0
    }

    /// Place on the screen of the n-th find, if it is visible.
    fn cell(&self, n: usize, size: (u32, u32)) -> Option<Rect> {
        let (row, column) = (n / columns(size), n % columns(size));
        let row = row.checked_sub(self.first_row).filter(|r| *r < rows(size))?;
        Some(Rect::new(Self::left(size) + column as f32 * CELL.0, TOP + row as f32 * CELL.1, CELL.0, CELL.1))
    }

    fn foot(size: (u32, u32)) -> [(Rect, Leave, &'static str); 2] {
        let y = size.1 as f32 - FOOT + 10.0;
        [
            (Rect::new(SIDE, y, 96.0, 34.0), Leave::Lock, "Kilitle"),
            (Rect::new(SIDE + 104.0, y, 210.0, 34.0), Leave::Ask, "Kapat, uyku ya da çıkış"),
        ]
    }

    fn cell_at(&self, at: (f64, f64), size: (u32, u32)) -> Option<usize> {
        (0..self.found.len()).find(|n| self.cell(*n, size).is_some_and(|r| r.has(at)))
    }

    pub fn hit(&self, at: (f64, f64), size: (u32, u32)) -> Option<Hit> {
        if let Some((_, how, _)) = Self::foot(size).into_iter().find(|(r, ..)| r.has(at)) {
            return Some(Hit::Leave(how));
        }
        Some(Hit::App(self.found[self.cell_at(at, size)?]))
    }

    pub fn point(&mut self, at: (f64, f64), size: (u32, u32)) -> bool {
        let foot = Self::foot(size).iter().position(|(r, ..)| r.has(at));
        let mut changed = std::mem::replace(&mut self.foot, foot) != foot;
        if let Some(n) = self.cell_at(at, size) {
            changed |= std::mem::replace(&mut self.chosen, n) != n;
        }
        changed
    }

    pub fn draw(&self, c: &mut Canvas, size: (u32, u32), apps: &[App], fonts: &Fonts, icons: &mut Icons, p: Palette) {
        let all = Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32);
        c.fill(all, 16.0, p.ground, 1.0);
        c.outline(all, 16.0, p.line, 1.0);
        let search = Rect::new(SIDE, 18.0, all.w - 2.0 * SIDE, 42.0);
        c.fill(search, 8.0, p.field, 1.0);
        c.outline(search, 8.0, p.blue, 1.5);
        let y = search.y + search.h / 2.0;
        // The end of a long text is what is being typed.
        let mut shown = self.text.as_str();
        while fonts.width(shown, 15.0, false) > search.w - 32.0 {
            shown = &shown[shown.chars().next().map_or(0, char::len_utf8)..];
        }
        let end = search.x + 14.0 + fonts.width(shown, 15.0, false);
        if shown.is_empty() {
            c.text(fonts, "Uygulama ara", search.x + 18.0, y, 15.0, false, p.quiet);
        }
        c.text(fonts, shown, search.x + 14.0, y, 15.0, false, p.text);
        c.fill(Rect::new(end + 1.0, y - 10.0, 1.5, 20.0), 0.5, p.blue, 1.0);

        if self.found.is_empty() {
            let text = fonts.fit(&format!("Adında \"{}\" geçen uygulama yok", self.text.trim()), 14.5, false, all.w - 2.0 * SIDE);
            c.text_centered(fonts, &text, all.w / 2.0, TOP + 60.0, 14.5, false, p.quiet);
        }
        for (n, app) in self.found.iter().enumerate() {
            let (Some(r), Some(app)) = (self.cell(n, size), apps.get(*app)) else { continue };
            if n == self.chosen {
                c.fill(Rect::new(r.x + 4.0, r.y + 2.0, r.w - 8.0, r.h - 4.0), 10.0, p.field, 1.0);
            }
            let middle = r.x + r.w / 2.0;
            c.icon(icons, &app.icon, middle - 24.0, r.y + 12.0, 48.0);
            for (line, text) in two_lines(fonts, &app.name, 12.5, r.w - 14.0).iter().enumerate() {
                c.text_centered(fonts, text, middle, r.y + 71.0 + line as f32 * 16.0, 12.5, false, p.text);
            }
        }
        let total = self.found.len().div_ceil(columns(size));
        if total > rows(size) {
            let track = (rows(size) as f32) * CELL.1 - 8.0;
            let part = rows(size) as f32 / total as f32;
            let y = TOP + 4.0 + track * self.first_row as f32 / total as f32;
            c.fill(Rect::new(all.w - 10.0, y, 4.0, track * part), 2.0, p.line, 1.0);
        }
        for (i, (r, _, text)) in Self::foot(size).into_iter().enumerate() {
            c.fill(r, 7.0, if self.foot == Some(i) { p.line } else { p.field }, 1.0);
            c.text_centered(fonts, text, r.x + r.w / 2.0, r.y + r.h / 2.0, 13.5, false, p.text);
        }
    }
}

fn two_lines(fonts: &Fonts, name: &str, size: f32, room: f32) -> Vec<String> {
    if fonts.width(name, size, false) <= room {
        return vec![name.into()];
    }
    let mut first = String::new();
    let mut rest = name;
    while let Some((word, tail)) = rest.split_once(' ') {
        let longer = if first.is_empty() { word.to_string() } else { format!("{first} {word}") };
        if fonts.width(&longer, size, false) > room {
            break;
        }
        first = longer;
        rest = tail;
    }
    if first.is_empty() {
        return vec![fonts.fit(name, size, false, room)];
    }
    vec![first, fonts.fit(rest, size, false, room)]
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Choice {
    Window(usize),
    New,
    Pin,
    Close,
}

/// What a right click on the dock offers.
#[derive(Default)]
pub struct Menu {
    pub app: String,
    pub windows: Vec<OrgKdePlasmaWindow>,
    lines: Vec<(Choice, String)>,
    chosen: Option<usize>,
    width: f32,
}

const LINE: f32 = 34.0;

impl Menu {
    pub fn of(dock: &Dock, item: usize, windows: &[Window], fonts: &Fonts) -> Option<Menu> {
        let Some(Item::App { id, windows: mine, pinned, .. }) = dock.items.get(item) else { return None };
        let mine: Vec<&Window> = mine.iter().filter_map(|w| windows.get(*w)).collect();
        let mut lines: Vec<(Choice, String)> =
            mine.iter().take(10).enumerate().map(|(i, w)| (Choice::Window(i), fonts.fit(&w.title, 13.5, false, 300.0))).collect();
        lines.push((Choice::New, if mine.is_empty() { "Aç" } else { "Yeni pencere" }.into()));
        lines.push((Choice::Pin, if *pinned { "Dock'tan kaldır" } else { "Dock'ta tut" }.into()));
        match mine.len() {
            0 => {}
            1 => lines.push((Choice::Close, "Kapat".into())),
            n => lines.push((Choice::Close, format!("{n} pencereyi kapat"))),
        }
        let width = lines.iter().map(|(_, t)| fonts.width(t, 13.5, false)).fold(120.0, f32::max) + 36.0;
        Some(Menu { app: id.clone(), windows: mine.iter().map(|w| w.handle.clone()).collect(), lines, chosen: None, width })
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width.ceil() as u32, (self.lines.len() as f32 * LINE + 12.0) as u32)
    }

    fn line(&self, i: usize) -> Rect {
        Rect::new(6.0, 6.0 + i as f32 * LINE, self.width - 12.0, LINE)
    }

    pub fn point(&mut self, at: (f64, f64)) -> bool {
        let now = (0..self.lines.len()).find(|i| self.line(*i).has(at));
        std::mem::replace(&mut self.chosen, now) != now
    }

    pub fn hit(&self, at: (f64, f64)) -> Option<Choice> {
        (0..self.lines.len()).find(|i| self.line(*i).has(at)).map(|i| self.lines[i].0)
    }

    pub fn step(&mut self, by: i32) {
        let count = self.lines.len() as i32;
        let now = self.chosen.map_or(if by > 0 { -1 } else { 0 }, |c| c as i32);
        self.chosen = Some((now + by).rem_euclid(count.max(1)) as usize);
    }

    pub fn chosen(&self) -> Option<Choice> {
        self.lines.get(self.chosen?).map(|l| l.0)
    }

    pub fn draw(&self, c: &mut Canvas, fonts: &Fonts, p: Palette) {
        let (w, h) = self.size();
        let all = Rect::new(0.0, 0.0, w as f32, h as f32);
        c.fill(all, 10.0, p.ground, 1.0);
        c.outline(all, 10.0, p.line, 1.0);
        for (i, (choice, text)) in self.lines.iter().enumerate() {
            let r = self.line(i);
            if self.chosen == Some(i) {
                c.fill(r, 6.0, p.field, 1.0);
            }
            // Windows first, then what can be done.
            if i > 0 && *choice == Choice::New {
                c.fill(Rect::new(r.x + 6.0, r.y - 0.5, r.w - 12.0, 1.0), 0.0, p.line, 1.0);
            }
            c.text(fonts, text, r.x + 12.0, r.y + r.h / 2.0, 13.5, false, p.text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (u32, u32) = (712, 548);

    fn grid(count: usize) -> Grid {
        Grid { found: (0..count).collect(), ..Grid::default() }
    }

    #[test]
    fn keys_keep_the_choice_visible() {
        assert_eq!((columns(SIZE), rows(SIZE)), (6, 4));
        let mut g = grid(50);
        g.step(-1, SIZE);
        assert_eq!(g.chosen, 0);
        for _ in 0..20 {
            g.step(6, SIZE);
            assert!(g.cell(g.chosen, SIZE).is_some());
        }
        assert_eq!(g.chosen, 49);
        g.step(-49, SIZE);
        assert_eq!(g.first_row, 0);
    }

    #[test]
    fn scrolling_ends_at_the_last_row() {
        let mut g = grid(50);
        for _ in 0..99 {
            g.scroll(1, SIZE);
        }
        assert_eq!(g.first_row, 5);
        assert!(!grid(3).scroll(1, SIZE));
        assert!(!grid(0).scroll(1, SIZE));
    }

    #[test]
    fn a_click_finds_what_is_drawn() {
        let mut g = grid(50);
        g.scroll(1, SIZE);
        assert_eq!(g.hit((25.0, 80.0), SIZE), Some(Hit::App(6)));
        assert_eq!(g.hit((30.0, 510.0), SIZE), Some(Hit::Leave(Leave::Lock)));
        assert_eq!(g.hit((30.0, 30.0), SIZE), None);
        let mut empty = grid(0);
        empty.step(1, SIZE);
        assert_eq!((empty.chosen(), empty.hit((25.0, 80.0), SIZE)), (None, None));
    }

    #[test]
    fn small_screens_get_a_smaller_launcher() {
        assert_eq!(launcher_size(Some((1920, 1080))), SIZE);
        assert_eq!(launcher_size(Some((300, 200))), (320, 300));
        assert!(columns((320, 300)) >= 1 && rows((320, 300)) >= 1);
    }

    #[test]
    fn a_full_dock_stays_on_the_screen() {
        let apps: Vec<App> = vec![];
        let mut d = Dock::default();
        d.build(&apps, &[], &[], true, 1280);
        assert_eq!(d.items.len(), 2);
        assert_eq!(d.at((d.middle(1) as f64, 60.0)), Some(1));
        assert_eq!(d.at((5.0, 5.0)), None);
    }
}

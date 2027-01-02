//! The island: a dark pill at the top of the screen with the time and what goes
//! on now. A click opens it, with the buttons for music.

use std::time::{Duration, Instant};

use foxai_update_core::dock::Mode;

use crate::paint::{Canvas, Fonts, Palette, Rect, Rgb};

/// The surface. The pill grows within it; the rest lets clicks through.
pub const SIZE: (u32, u32) = (400, 164);
const GROUND: Rgb = 0x0B0F14;
const TEXT: Rgb = 0xF2F5F8;
const QUIET: Rgb = 0xA3B1BF;
const TOP: f32 = 3.0;
const LOW: f32 = 26.0;
const TIME: Duration = Duration::from_millis(190);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    /// Name on the bus, to send the buttons to.
    pub player: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Power {
    pub percent: u8,
    pub charging: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touch {
    Open,
    Close,
    Previous,
    Play,
    Next,
}

#[derive(Default)]
pub struct Island {
    pub clock: String,
    pub date: String,
    pub track: Option<Track>,
    pub power: Option<Power>,
    pub mode: Mode,
    /// The furthest of the programs that report one.
    pub progress: Option<f32>,
    /// What a countdown still has, and what it is for.
    pub count: Option<(String, String)>,
    open: bool,
    /// When it began to open or close, and from where.
    moved: Option<(Instant, f32)>,
}

impl Island {
    /// 0 closed, 1 open.
    fn grown(&self, now: Instant) -> f32 {
        let end = if self.open { 1.0 } else { 0.0 };
        let Some((began, from)) = self.moved else { return end };
        let t = (now.duration_since(began).as_secs_f32() / TIME.as_secs_f32()).clamp(0.0, 1.0);
        from + (end - from) * (1.0 - (1.0 - t).powi(3))
    }

    pub fn moving(&self, now: Instant) -> bool {
        self.moved.is_some_and(|(began, _)| now.duration_since(began) < TIME)
    }

    /// `still`: the user wants no animations.
    pub fn turn(&mut self, open: bool, still: bool, now: Instant) -> bool {
        if self.open == open {
            return false;
        }
        let from = self.grown(now);
        self.open = open;
        self.moved = (!still).then_some((now, from));
        true
    }

    /// The short pieces beside the clock while it is closed.
    fn battery(&self) -> Option<String> {
        let p = self.power?;
        (self.mode == Mode::Laptop || p.charging || p.percent <= 20).then(|| format!("%{}", p.percent))
    }

    fn closed_width(&self, fonts: &Fonts) -> f32 {
        let mut w = fonts.width(&self.clock, 12.5, true) + 36.0;
        if let Some(t) = self.track.as_ref().filter(|t| t.playing) {
            w += fonts.width(&fonts.fit(&t.title, 10.5, false, 150.0), 10.5, false) + 28.0;
        }
        if let Some(b) = self.battery() {
            w += fonts.width(&b, 10.5, false) + 12.0;
        }
        if let Some((left, _)) = &self.count {
            w += fonts.width(left, 11.0, true) + 12.0;
        }
        if self.progress.is_some() {
            w += 52.0;
        }
        w
    }

    fn open_height(&self) -> f32 {
        if self.track.is_some() { 150.0 } else { 92.0 }
    }

    pub fn pill(&self, fonts: &Fonts, now: Instant) -> Rect {
        let t = self.grown(now);
        let (w, h) = (self.closed_width(fonts), LOW);
        let (w, h) = (w + (360.0 - w) * t, h + (self.open_height() - h) * t);
        Rect::new((SIZE.0 as f32 - w) / 2.0, TOP, w, h)
    }

    fn button(&self, n: usize) -> Rect {
        Rect::new(SIZE.0 as f32 / 2.0 - 66.0 + n as f32 * 48.0, TOP + 108.0, 36.0, 34.0)
    }

    pub fn touch(&self, at: (f64, f64)) -> Touch {
        if !self.open {
            return Touch::Open;
        }
        let on = |n| self.track.is_some() && self.button(n).has(at);
        match () {
            _ if on(0) => Touch::Previous,
            _ if on(1) => Touch::Play,
            _ if on(2) => Touch::Next,
            _ => Touch::Close,
        }
    }

    pub fn draw(&self, c: &mut Canvas, fonts: &Fonts, colors: Palette, now: Instant) {
        let (pill, t) = (self.pill(fonts, now), self.grown(now));
        let radius = (pill.h / 2.0).min(13.0 + 9.0 * t);
        c.fill(pill, radius, GROUND, 1.0);
        // Where the desktop is dark as well, an edge keeps it apart.
        c.outline(pill, radius, 0x2A3542, 1.0);
        // While it grows neither side fits: only the clock is shown then.
        if t > 0.85 && self.open {
            self.draw_open(c, fonts, colors, pill);
        } else if t < 0.15 && !self.open {
            self.draw_closed(c, fonts, colors, pill);
        } else {
            c.text_centered(fonts, &self.clock, pill.x + pill.w / 2.0, TOP + LOW / 2.0, 12.5, true, TEXT);
        }
    }

    fn draw_closed(&self, c: &mut Canvas, fonts: &Fonts, colors: Palette, pill: Rect) {
        let y = TOP + LOW / 2.0;
        let mut x = pill.x + 18.0;
        if let Some(track) = self.track.as_ref().filter(|t| t.playing) {
            for (i, h) in [7.0, 12.0, 9.0].into_iter().enumerate() {
                c.fill(Rect::new(x + i as f32 * 4.0, y - h / 2.0, 2.5, h), 1.2, colors.blue, 1.0);
            }
            let title = fonts.fit(&track.title, 10.5, false, 150.0);
            c.text(fonts, &title, x + 16.0, y, 10.5, false, QUIET);
            x += fonts.width(&title, 10.5, false) + 28.0;
        }
        c.text(fonts, &self.clock, x, y, 12.5, true, TEXT);
        x += fonts.width(&self.clock, 12.5, true) + 12.0;
        if let Some(b) = self.battery() {
            c.text(fonts, &b, x, y, 10.5, false, if self.power.is_some_and(|p| p.charging) { colors.blue } else { QUIET });
            x += fonts.width(&b, 10.5, false) + 12.0;
        }
        if let Some((left, _)) = &self.count {
            c.text(fonts, left, x, y, 11.0, true, QUIET);
            x += fonts.width(left, 11.0, true) + 12.0;
        }
        if let Some(p) = self.progress {
            bar(c, Rect::new(x, y - 2.0, 40.0, 4.0), p, colors.blue);
        }
    }

    fn draw_open(&self, c: &mut Canvas, fonts: &Fonts, colors: Palette, pill: Rect) {
        let (left, right) = (pill.x + 22.0, pill.x + pill.w - 22.0);
        c.text(fonts, &self.clock, left, TOP + 30.0, 20.0, true, TEXT);
        c.text(fonts, &self.date, left, TOP + 58.0, 11.0, false, QUIET);
        let mut side = vec![];
        if let Some(p) = self.power {
            side.push(format!("Pil %{}{}", p.percent, if p.charging { ", şarj oluyor" } else { "" }));
        }
        if self.mode != Mode::Normal {
            side.push(self.mode.label().into());
        }
        if let Some((left, about)) = &self.count {
            side.insert(0, if about.is_empty() { format!("Sayaç {left}") } else { format!("{} {left}", fonts.fit(about, 11.0, false, 130.0)) });
        }
        // A third line would lie on the bar below.
        for (i, text) in side.iter().take(2).enumerate() {
            let x = right - fonts.width(text, 11.0, false);
            c.text(fonts, text, x, TOP + 30.0 + i as f32 * 22.0, 11.0, false, QUIET);
        }
        if let Some(p) = self.progress {
            bar(c, Rect::new(left, TOP + 76.0, pill.w - 44.0, 4.0), p, colors.blue);
        }
        let Some(track) = &self.track else { return };
        let line = if track.artist.is_empty() { track.title.clone() } else { format!("{}, {}", track.title, track.artist) };
        c.text(fonts, &fonts.fit(&line, 11.5, true, pill.w - 44.0), left, TOP + 93.0, 11.5, true, TEXT);
        for n in 0..3 {
            let r = self.button(n);
            let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
            match (n, track.playing) {
                (0, _) => {
                    c.triangle([(x + 6.0, y - 7.0), (x + 6.0, y + 7.0), (x - 5.0, y)], TEXT);
                    c.fill(Rect::new(x - 8.0, y - 7.0, 2.5, 14.0), 1.0, TEXT, 1.0);
                }
                (1, true) => {
                    c.fill(Rect::new(x - 6.5, y - 8.0, 4.5, 16.0), 1.0, TEXT, 1.0);
                    c.fill(Rect::new(x + 2.0, y - 8.0, 4.5, 16.0), 1.0, TEXT, 1.0);
                }
                (1, false) => c.triangle([(x - 5.0, y - 8.5), (x - 5.0, y + 8.5), (x + 9.0, y)], TEXT),
                _ => {
                    c.triangle([(x - 6.0, y - 7.0), (x - 6.0, y + 7.0), (x + 5.0, y)], TEXT);
                    c.fill(Rect::new(x + 5.5, y - 7.0, 2.5, 14.0), 1.0, TEXT, 1.0);
                }
            }
        }
    }
}

fn bar(c: &mut Canvas, r: Rect, part: f32, rgb: Rgb) {
    c.fill(r, r.h / 2.0, 0x2A3542, 1.0);
    c.fill(Rect::new(r.x, r.y, (r.w * part.clamp(0.0, 1.0)).max(r.h), r.h), r.h / 2.0, rgb, 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(playing: bool) -> Option<Track> {
        Some(Track { player: "x".into(), title: "Çok uzun bir şarkı adı ki hiçbir yere sığmasın".repeat(4), artist: "A".into(), playing })
    }

    #[test]
    fn it_opens_and_closes_over_time() {
        let (mut i, t) = (Island::default(), Instant::now());
        assert!(i.turn(true, false, t) && !i.turn(true, false, t));
        let half = i.grown(t + TIME / 3);
        assert!(half > 0.3 && half < 1.0 && i.moving(t + TIME / 3));
        assert_eq!((i.grown(t + TIME), i.moving(t + TIME)), (1.0, false));
        // Turning back on the way starts where it is.
        i.turn(false, false, t + TIME / 3);
        assert!((i.grown(t + TIME / 3) - half).abs() < 0.01);
        assert!(i.turn(true, true, t) && i.grown(t) == 1.0);
    }

    #[test]
    fn buttons_work_only_where_they_are_shown() {
        let mut i = Island { track: track(true), ..Island::default() };
        let middle = |r: Rect| (f64::from(r.x + r.w / 2.0), f64::from(r.y + r.h / 2.0));
        let (a, b, c) = (middle(i.button(0)), middle(i.button(1)), middle(i.button(2)));
        assert_eq!(i.touch(b), Touch::Open);
        i.turn(true, true, Instant::now());
        assert_eq!([i.touch(a), i.touch(b), i.touch(c), i.touch((60.0, 20.0))], [Touch::Previous, Touch::Play, Touch::Next, Touch::Close]);
        i.track = None;
        assert_eq!(i.touch(b), Touch::Close);
    }

    #[test]
    fn it_stays_within_its_surface() {
        let Ok(fonts) = Fonts::load() else { return };
        let mut i = Island { clock: "23:59".into(), track: track(true), power: Some(Power { percent: 100, charging: true }), progress: Some(0.5), count: Some(("23:59:59".into(), "x".repeat(40))), mode: Mode::Laptop, ..Island::default() };
        for open in [false, true] {
            i.turn(open, true, Instant::now());
            let p = i.pill(&fonts, Instant::now());
            assert!(p.x >= 0.0 && p.x + p.w <= SIZE.0 as f32 && p.y + p.h <= SIZE.1 as f32, "{p:?}");
        }
    }
}

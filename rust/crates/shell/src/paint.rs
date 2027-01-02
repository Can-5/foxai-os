//! Drawing in memory: shapes, text and icons.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use anyhow::{Context, Result};
use resvg::tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, PremultipliedColorU8, Stroke, Transform};
use resvg::usvg;

use foxai_update_core::color::readable;

pub type Rgb = u32;

#[derive(Clone, Copy)]
pub struct Palette {
    pub ground: Rgb,
    pub field: Rgb,
    pub line: Rgb,
    pub text: Rgb,
    pub quiet: Rgb,
    pub blue: Rgb,
    pub fox: Rgb,
}

/// The same colours as in the other FoxAI windows, with the user's accent.
pub fn palette(dark: bool, accent: Option<Rgb>) -> Palette {
    let mut p = base(dark);
    if let Some(accent) = accent {
        p.blue = readable(accent, p.ground);
    }
    p
}

fn base(dark: bool) -> Palette {
    if dark {
        Palette { ground: 0x151B22, field: 0x2A3542, line: 0x3B4857, text: 0xE8EDF2, quiet: 0xA3B1BF, blue: 0x6BB4F5, fox: 0xFF9A5C }
    } else {
        Palette { ground: 0xE9EFF5, field: 0xFFFFFF, line: 0xC9D4DF, text: 0x1B2733, quiet: 0x546373, blue: 0x146BC0, fox: 0xBF4A12 }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn has(self, at: (f64, f64)) -> bool {
        let (x, y) = (at.0 as f32, at.1 as f32);
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

pub struct Fonts {
    regular: FontVec,
    strong: FontVec,
}

impl Fonts {
    pub fn load() -> Result<Fonts> {
        let read = |name: &str| -> Result<FontVec> {
            let path = Path::new("/usr/share/fonts/google-noto").join(name);
            let bytes = fs::read(&path).with_context(|| format!("Yazı tipi okunamadı: {}", path.display()))?;
            Ok(FontVec::try_from_vec(bytes)?)
        };
        Ok(Fonts { regular: read("NotoSans-Regular.ttf")?, strong: read("NotoSans-SemiBold.ttf")? })
    }

    fn pick(&self, strong: bool) -> &FontVec {
        if strong { &self.strong } else { &self.regular }
    }

    pub fn width(&self, text: &str, size: f32, strong: bool) -> f32 {
        let font = self.pick(strong).as_scaled(PxScale::from(size * 1.36));
        text.chars().map(|c| font.h_advance(font.glyph_id(c))).sum()
    }

    /// Shortens with "…" to what fits.
    pub fn fit(&self, text: &str, size: f32, strong: bool, room: f32) -> String {
        if self.width(text, size, strong) <= room {
            return text.into();
        }
        let mut out: String = text.into();
        while out.pop().is_some() {
            let tried = format!("{}…", out.trim_end());
            if self.width(&tried, size, strong) <= room {
                return tried;
            }
        }
        String::new()
    }
}

/// A picture measured in logical pixels.
pub struct Canvas {
    pub map: Pixmap,
    scale: f32,
}

fn color(rgb: Rgb, alpha: f32) -> Color {
    Color::from_rgba8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, (alpha * 255.0) as u8)
}

fn round_path(r: Rect, radius: f32) -> Option<resvg::tiny_skia::Path> {
    let k = radius * 0.5523;
    let (l, t, rt, b, q) = (r.x, r.y, r.x + r.w, r.y + r.h, radius);
    let mut p = PathBuilder::new();
    p.move_to(l + q, t);
    p.line_to(rt - q, t);
    p.cubic_to(rt - q + k, t, rt, t + q - k, rt, t + q);
    p.line_to(rt, b - q);
    p.cubic_to(rt, b - q + k, rt - q + k, b, rt - q, b);
    p.line_to(l + q, b);
    p.cubic_to(l + q - k, b, l, b - q + k, l, b - q);
    p.line_to(l, t + q);
    p.cubic_to(l, t + q - k, l + q - k, t, l + q, t);
    p.close();
    p.finish()
}

#[expect(clippy::too_many_arguments, reason = "place, size, weight and colour of a text")]
impl Canvas {
    pub fn new(width: u32, height: u32, scale: u32) -> Option<Canvas> {
        Some(Canvas { map: Pixmap::new(width * scale, height * scale)?, scale: scale as f32 })
    }

    pub fn fill(&mut self, r: Rect, radius: f32, rgb: Rgb, alpha: f32) {
        let Some(path) = round_path(r, radius) else { return };
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
        paint.set_color(color(rgb, alpha));
        self.map.fill_path(&path, &paint, FillRule::Winding, Transform::from_scale(self.scale, self.scale), None);
    }

    pub fn outline(&mut self, r: Rect, radius: f32, rgb: Rgb, width: f32) {
        let half = width / 2.0;
        let r = Rect::new(r.x + half, r.y + half, r.w - width, r.h - width);
        let Some(path) = round_path(r, radius - half) else { return };
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
        paint.set_color(color(rgb, 1.0));
        let stroke = Stroke { width, ..Stroke::default() };
        self.map.stroke_path(&path, &paint, &stroke, Transform::from_scale(self.scale, self.scale), None);
    }

    pub fn triangle(&mut self, [a, b, c]: [(f32, f32); 3], rgb: Rgb) {
        let mut path = PathBuilder::new();
        path.move_to(a.0, a.1);
        path.line_to(b.0, b.1);
        path.line_to(c.0, c.1);
        path.close();
        let Some(path) = path.finish() else { return };
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
        paint.set_color(color(rgb, 1.0));
        self.map.fill_path(&path, &paint, FillRule::Winding, Transform::from_scale(self.scale, self.scale), None);
    }

    /// A line that leaves and arrives level, as the trail in the wallpaper.
    pub fn sweep(&mut self, from: (f32, f32), to: (f32, f32), rgb: Rgb, width: f32, alpha: f32) {
        let middle = (from.0 + to.0) / 2.0;
        let mut path = PathBuilder::new();
        path.move_to(from.0, from.1);
        path.cubic_to(middle, from.1, middle, to.1, to.0, to.1);
        self.stroke(path, rgb, width, alpha);
    }

    pub fn ring(&mut self, middle: (f32, f32), radius: f32, rgb: Rgb, width: f32) {
        let mut path = PathBuilder::new();
        path.push_circle(middle.0, middle.1, radius);
        self.stroke(path, rgb, width, 1.0);
    }

    fn stroke(&mut self, path: PathBuilder, rgb: Rgb, width: f32, alpha: f32) {
        let Some(path) = path.finish() else { return };
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
        paint.set_color(color(rgb, alpha));
        let stroke = Stroke { width, ..Stroke::default() };
        self.map.stroke_path(&path, &paint, &stroke, Transform::from_scale(self.scale, self.scale), None);
    }

    /// `y` is the middle of the line.
    pub fn text(&mut self, fonts: &Fonts, text: &str, x: f32, y: f32, size: f32, strong: bool, rgb: Rgb) {
        let font = fonts.pick(strong);
        let scaled = font.as_scaled(PxScale::from(size * 1.36 * self.scale));
        let base = y * self.scale + size * 0.36 * self.scale;
        let mut at = x * self.scale;
        let (w, h) = (self.map.width() as i32, self.map.height() as i32);
        let ink = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8].map(f32::from);
        for c in text.chars() {
            let id = scaled.glyph_id(c);
            let glyph = id.with_scale_and_position(scaled.scale(), point(at, base.round()));
            at += scaled.h_advance(id);
            let Some(shape) = font.outline_glyph(glyph) else { continue };
            let b = shape.px_bounds();
            let pixels = self.map.pixels_mut();
            shape.draw(|gx, gy, cover| {
                let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                if px < 0 || py < 0 || px >= w || py >= h {
                    return;
                }
                let dot = &mut pixels[(py * w + px) as usize];
                let cover = cover.clamp(0.0, 1.0);
                let mix = |old: u8, new: f32| (f32::from(old) * (1.0 - cover) + new * cover).round() as u8;
                let a = mix(dot.alpha(), 255.0);
                let [r, g, bl] = [mix(dot.red(), ink[0]), mix(dot.green(), ink[1]), mix(dot.blue(), ink[2])].map(|v| v.min(a));
                if let Some(new) = PremultipliedColorU8::from_rgba(r, g, bl, a) {
                    *dot = new;
                }
            });
        }
    }

    pub fn text_centered(&mut self, fonts: &Fonts, text: &str, middle: f32, y: f32, size: f32, strong: bool, rgb: Rgb) {
        let x = middle - fonts.width(text, size, strong) / 2.0;
        self.text(fonts, text, x, y, size, strong, rgb);
    }

    pub fn icon(&mut self, icons: &mut Icons, name: &str, x: f32, y: f32, size: f32) {
        let pixels = (size * self.scale) as u32;
        if let Some(picture) = icons.get(name, pixels) {
            let (x, y) = ((x * self.scale).round() as i32, (y * self.scale).round() as i32);
            self.map.draw_pixmap(x, y, picture.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
    }

    /// Copies into a Wayland buffer, which wants blue first.
    pub fn copy_to(&self, target: &mut [u8]) {
        for (to, from) in target.as_chunks_mut::<4>().0.iter_mut().zip(self.map.data().as_chunks::<4>().0) {
            to.copy_from_slice(&[from[2], from[1], from[0], from[3]]);
        }
    }
}

/// Icons by name, drawn once for each size.
pub struct Icons {
    folders: Vec<PathBuf>,
    themes: Vec<String>,
    kept: HashMap<(String, u32), Option<Pixmap>>,
}

const FALLBACK: &str = "application-x-executable";
/// More than this never comes from an honest icon.
const LARGEST_FILE: u64 = 4 << 20;

impl Icons {
    pub fn new(data: &[PathBuf], dark: bool) -> Icons {
        let config = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config/kdeglobals")).unwrap_or_default();
        let chosen = fs::read_to_string(config).ok().and_then(|t| icon_theme(&t));
        let breeze = if dark { ["breeze-dark", "breeze"] } else { ["breeze", "breeze-dark"] };
        let mut themes: Vec<String> = chosen.into_iter().collect();
        themes.extend(breeze.iter().chain(&["hicolor"]).map(|t| t.to_string()));
        themes.dedup();
        let folders = data.iter().map(|d| d.join("icons")).collect();
        Icons { folders, themes, kept: HashMap::new() }
    }

    fn get(&mut self, name: &str, size: u32) -> Option<&Pixmap> {
        let key = (name.to_string(), size);
        if !self.kept.contains_key(&key) {
            let mut made = self.find(name, size).and_then(|p| draw(&p, size));
            if made.is_none() && name != FALLBACK {
                made = self.find(FALLBACK, size).and_then(|p| draw(&p, size));
            }
            self.kept.insert(key.clone(), made);
        }
        self.kept.get(&key)?.as_ref()
    }


    fn find(&self, name: &str, size: u32) -> Option<PathBuf> {
        if name.starts_with('/') {
            return Some(PathBuf::from(name)).filter(|p| p.is_file());
        }
        if name.is_empty() || name.contains('/') {
            return None;
        }
        // Large first: shrinking looks better than stretching.
        let mut sizes = [48u32, 64, 96, 128, 256, 512, 32, 24, 22, 16];
        sizes.sort_by_key(|s| if *s >= size { (0, *s) } else { (1, u32::MAX - *s) });
        for theme in &self.themes {
            for folder in &self.folders {
                let base = folder.join(theme);
                if !base.is_dir() {
                    continue;
                }
                for kind in ["apps", "preferences", "actions", "categories", "devices", "places", "mimetypes"] {
                    let mut tries = vec![base.join("scalable").join(kind).join(format!("{name}.svg"))];
                    for s in sizes {
                        tries.push(base.join(kind).join(s.to_string()).join(format!("{name}.svg")));
                        for ending in ["png", "svg"] {
                            tries.push(base.join(format!("{s}x{s}")).join(kind).join(format!("{name}.{ending}")));
                        }
                    }
                    if let Some(hit) = tries.into_iter().find(|p| p.is_file()) {
                        return Some(hit);
                    }
                }
            }
        }
        let loose = Path::new("/usr/share/pixmaps");
        ["svg", "png"].iter().map(|e| loose.join(format!("{name}.{e}"))).find(|p| p.is_file())
    }
}

fn icon_theme(kdeglobals: &str) -> Option<String> {
    kdeglobals
        .lines()
        .skip_while(|l| l.trim() != "[Icons]")
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .find_map(|l| l.strip_prefix("Theme="))
        .map(str::trim)
        .filter(|t| !t.is_empty() && !t.contains('/') && !t.starts_with('.'))
        .map(String::from)
}

fn draw(path: &Path, size: u32) -> Option<Pixmap> {
    if fs::metadata(path).ok()?.len() > LARGEST_FILE {
        return None;
    }
    let mut out = Pixmap::new(size, size)?;
    let bytes = fs::read(path).ok()?;
    if path.extension().is_some_and(|e| e == "png") {
        let picture = Pixmap::decode_png(&bytes).ok()?;
        let by = size as f32 / picture.width().max(picture.height()) as f32;
        let paint = PixmapPaint { quality: resvg::tiny_skia::FilterQuality::Bicubic, ..PixmapPaint::default() };
        let (dx, dy) = ((size as f32 - picture.width() as f32 * by) / 2.0, (size as f32 - picture.height() as f32 * by) / 2.0);
        out.draw_pixmap(0, 0, picture.as_ref(), &paint, Transform::from_row(by, 0.0, 0.0, by, dx, dy), None);
    } else {
        // No folder is given: an icon may not pull in other files.
        let tree = usvg::Tree::from_data(&bytes, &usvg::Options::default()).ok()?;
        let by = size as f32 / tree.size().width().max(tree.size().height());
        resvg::render(&tree, Transform::from_scale(by, by), &mut out.as_mut());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_is_read_from_its_group_only() {
        assert_eq!(icon_theme("[General]\nTheme=no\n[Icons]\nTheme=Papirus\n").as_deref(), Some("Papirus"));
        assert_eq!(icon_theme("[Icons]\nTheme=../../x\n"), None);
        assert_eq!(icon_theme(""), None);
    }

    #[test]
    fn icons_come_from_the_nearest_size() {
        let dir = tempfile::tempdir().unwrap();
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8"><rect width="8" height="8" fill="red"/></svg>"#;
        for at in ["icons/hicolor/scalable/apps", "icons/breeze/apps/48", "icons/breeze/apps/16"] {
            fs::create_dir_all(dir.path().join(at)).unwrap();
            fs::write(dir.path().join(at).join("a.svg"), svg).unwrap();
        }
        let mut icons = Icons { folders: vec![dir.path().join("icons")], themes: vec!["breeze".into(), "hicolor".into()], kept: HashMap::new() };
        assert!(icons.find("a", 40).unwrap().ends_with("breeze/apps/48/a.svg"));
        assert_eq!(icons.find("../a", 40), None);
        let p = icons.get("a", 40).unwrap();
        assert_eq!((p.width(), p.pixel(20, 20).unwrap().red()), (40, 255));
        assert!(icons.get("missing", 40).is_none());
    }

    #[test]
    fn broken_pictures_are_no_pictures() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.svg", "a.png"] {
            fs::write(dir.path().join(name), b"<svg").unwrap();
            assert!(draw(&dir.path().join(name), 32).is_none());
        }
    }
}

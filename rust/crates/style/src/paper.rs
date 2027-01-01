//! Wallpapers drawn in the user's colour. The window shows the same lines as
//! the file that is written.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use foxai_update_core::color::{Rgb, mix};
use foxai_update_core::state::write_atomic;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Form {
    /// The trail of the fox.
    Trail,
    /// Rings of a tree.
    Rings,
    /// Hills behind each other.
    Hills,
}

pub const FORMS: [(Form, &str); 3] = [(Form::Trail, "İz"), (Form::Rings, "Halkalar"), (Form::Hills, "Tepeler")];

pub struct Line {
    /// In a picture of 16 by 9.
    pub points: Vec<(f32, f32)>,
    pub color: Rgb,
    pub strong: bool,
    /// Coloured down to the lower edge.
    pub filled: bool,
}

pub struct Picture {
    pub ground: Rgb,
    pub lines: Vec<Line>,
}

pub const WIDE: f32 = 16.0;
pub const HIGH: f32 = 9.0;
// The outer rings are long: fewer points show as corners on a large screen.
const STEPS: usize = 240;

pub fn draw(form: Form, color: Rgb, dark: bool) -> Picture {
    let ground = if dark { mix(color, 0x111922, 0.90) } else { mix(color, 0xF4F7FA, 0.90) };
    let faint = mix(ground, color, if dark { 0.34 } else { 0.30 });
    let along = (0..=STEPS).map(|i| i as f32 / STEPS as f32);
    let lines = match form {
        Form::Trail => (0..23)
            .map(|i| {
                let n = i as f32;
                let (a, b) = (6.25 + n * 0.079, 1.08 + n.powf(1.25) * 0.124);
                let (x1, x2) = (WIDE * (0.30 + n * 0.006), WIDE * (0.61 - n * 0.003));
                let points = along.clone().map(|t| {
                    let k = [(1.0 - t).powi(3), 3.0 * t * (1.0 - t).powi(2), 3.0 * t * t * (1.0 - t), t.powi(3)];
                    (k[1] * x1 + k[2] * x2 + k[3] * WIDE, a * (k[0] + k[1]) + b * (k[2] + k[3]))
                });
                Line { points: points.collect(), color: if i == 8 { color } else { faint }, strong: i == 8, filled: false }
            })
            .collect(),
        Form::Rings => (0..24)
            .map(|i| {
                let r = 0.5 + i as f32 * 0.5;
                // The same for every ring, so that they never cross.
                let points = along.clone().map(|t| {
                    let w = t * std::f32::consts::TAU;
                    let grown = 1.0 + 0.10 * (2.0 * w + 0.6).sin() + 0.05 * (3.0 * w + 1.9).cos();
                    (11.6 + r * grown * w.cos(), 6.1 + r * grown * 0.9 * w.sin())
                });
                Line { points: points.collect(), color: if i == 7 { color } else { faint }, strong: i == 7, filled: false }
            })
            .collect(),
        Form::Hills => (0..6)
            .map(|i| {
                let n = i as f32;
                let points = along.clone().map(|t| {
                    let x = t * WIDE;
                    let y = 3.9 + n * 0.82 - 0.75 * (x * 0.42 + n * 1.7).sin() - 0.28 * (x * 0.95 + n * 2.9).cos();
                    (x, y)
                });
                let part = 0.10 + 0.13 * n;
                Line { points: points.collect(), color: mix(ground, color, f64::from(part)), strong: false, filled: true }
            })
            .collect(),
    };
    Picture { ground, lines }
}

fn svg(p: &Picture) -> String {
    const SCALE: f32 = 240.0;
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"3840\" height=\"2160\" viewBox=\"0 0 3840 2160\">\n<rect width=\"3840\" height=\"2160\" fill=\"#{:06x}\"/>\n",
        p.ground
    );
    for l in &p.lines {
        let mut path = String::new();
        for (i, (x, y)) in l.points.iter().enumerate() {
            path += &format!("{}{:.1} {:.1}", if i == 0 { "M" } else { "L" }, x * SCALE, y * SCALE);
        }
        out += &if l.filled {
            format!("<path d=\"{path}L3840 2160L0 2160Z\" fill=\"#{:06x}\"/>\n", l.color)
        } else {
            let width = if l.strong { 9 } else { 3 };
            format!("<path d=\"{path}\" fill=\"none\" stroke=\"#{:06x}\" stroke-width=\"{width}\" stroke-linejoin=\"round\" stroke-linecap=\"round\"/>\n", l.color)
        };
    }
    out + "</svg>\n"
}

/// Writes it as a wallpaper of Plasma, light and dark, and says where.
pub fn write(base: &Path, form: Form, color: Rgb) -> Result<PathBuf> {
    let name = format!("FoxAI-{}-{color:06x}", match form {
        Form::Trail => "iz",
        Form::Rings => "halkalar",
        Form::Hills => "tepeler",
    });
    let folder = base.join("wallpapers").join(&name);
    for (part, dark) in [("images", false), ("images_dark", true)] {
        let dir = folder.join("contents").join(part);
        fs::create_dir_all(&dir)?;
        write_atomic(&dir.join("3840x2160.svg"), svg(&draw(form, color, dark)).as_bytes())?;
    }
    let about = serde_json::json!({ "KPlugin": { "Id": name, "Name": format!("FoxAI #{color:06X}"), "License": "MIT", "Authors": [{ "Name": "FoxAI Style" }] } });
    write_atomic(&folder.join("metadata.json"), serde_json::to_string_pretty(&about)?.as_bytes())?;
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wallpaper_is_complete() {
        let dir = tempfile::tempdir().unwrap();
        for (form, _) in FORMS {
            let at = write(dir.path(), form, 0x146BC0).unwrap();
            let light = fs::read_to_string(at.join("contents/images/3840x2160.svg")).unwrap();
            let dark = fs::read_to_string(at.join("contents/images_dark/3840x2160.svg")).unwrap();
            assert!(light != dark && light.ends_with("</svg>\n") && !light.contains("NaN"));
            serde_json::from_slice::<serde_json::Value>(&fs::read(at.join("metadata.json")).unwrap()).unwrap();
        }
    }

    #[test]
    fn rings_do_not_cross() {
        let p = draw(Form::Rings, 0x146BC0, true);
        for pair in p.lines.windows(2) {
            let far = |l: &Line, i: usize| (l.points[i].0 - 11.6).hypot(l.points[i].1 - 6.1);
            assert!((0..=STEPS).all(|i| far(&pair[0], i) < far(&pair[1], i)));
        }
    }
}

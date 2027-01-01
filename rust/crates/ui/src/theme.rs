//! Colours and type. Cool ground and blue come from the FoxAI OS wallpaper;
//! orange, the fox, is kept for one thing: an update that is waiting.

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Theme, Visuals};
use foxai_update_core::color::{self, readable, text_on};

#[derive(Clone, Copy)]
pub struct Palette {
    pub ground: Color32,
    pub rail: Color32,
    pub field: Color32,
    pub line: Color32,
    pub text: Color32,
    pub quiet: Color32,
    /// What runs now, and the main action.
    pub blue: Color32,
    pub on_blue: Color32,
    /// An update that waits or is being tried.
    pub fox: Color32,
    pub bad: Color32,
}

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

const LIGHT: Palette = Palette {
    ground: hex(0xF7F9FB),
    rail: hex(0xE9EFF5),
    field: hex(0xFFFFFF),
    line: hex(0xC9D4DF),
    text: hex(0x1B2733),
    quiet: hex(0x546373),
    blue: hex(0x146BC0),
    on_blue: hex(0xFFFFFF),
    fox: hex(0xBF4A12),
    bad: hex(0xB3261E),
};

const DARK: Palette = Palette {
    ground: hex(0x1B222B),
    rail: hex(0x151B22),
    field: hex(0x242D38),
    line: hex(0x3B4857),
    text: hex(0xE8EDF2),
    quiet: hex(0xA3B1BF),
    blue: hex(0x6BB4F5),
    on_blue: hex(0x0E1A26),
    fox: hex(0xFF9A5C),
    bad: hex(0xFF8A80),
};

/// The accent of the desktop, made readable on the light and the dark ground.
static ACCENT: [AtomicU32; 2] = [AtomicU32::new(0x146BC0), AtomicU32::new(0x6BB4F5)];

fn colors(dark: bool) -> Palette {
    let blue = ACCENT[usize::from(dark)].load(Ordering::Relaxed);
    let base = if dark { DARK } else { LIGHT };
    Palette { blue: hex(blue), on_blue: hex(text_on(blue)), ..base }
}

pub fn palette(ui: &egui::Ui) -> Palette {
    colors(ui.visuals().dark_mode)
}

fn set_accent(ctx: &egui::Context, accent: color::Rgb) {
    for (place, ground) in ACCENT.iter().zip([0xF7F9FB, 0x1B222B]) {
        place.store(readable(accent, ground), Ordering::Relaxed);
    }
    style(ctx);
}

/// For showing a colour that the user may choose.
pub fn rgb(c: color::Rgb) -> Color32 {
    hex(c)
}

pub const TITLE: f32 = 24.0;
pub const HEADING: f32 = 17.0;
pub const BODY: f32 = 14.5;
pub const SMALL: f32 = 13.0;

pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    // The desktop's own type; egui's font is the fallback.
    let mut strong = fonts.families[&FontFamily::Proportional].clone();
    for (name, file) in [("noto", "NotoSans-Regular.ttf"), ("noto-strong", "NotoSans-SemiBold.ttf")] {
        let Ok(bytes) = fs::read(format!("/usr/share/fonts/google-noto/{file}")) else { continue };
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
        if name == "noto" {
            if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
                list.insert(0, name.into());
            }
        } else {
            strong.insert(0, name.into());
        }
    }
    fonts.families.insert(FontFamily::Name("strong".into()), strong);
    ctx.set_fonts(fonts);
    // Whoever reads larger text on the desktop reads it here too.
    let size = foxai_update_core::kconfig::read("kdeglobals", "General", "font");
    let size = size.and_then(|f| f.split(',').nth(1)?.parse::<f32>().ok()).unwrap_or(10.0);
    ctx.set_zoom_factor((size / 10.0).clamp(0.9, 1.6));
    #[cfg(debug_assertions)]
    if std::env::var_os("FOXAI_HELLO_THEME").is_some_and(|t| t == "light") {
        ctx.set_theme(Theme::Light);
    }

    style(ctx);
}

fn style(ctx: &egui::Context) {
    for (theme, p) in [(Theme::Light, colors(false)), (Theme::Dark, colors(true))] {
        ctx.style_mut_of(theme, |style| {
            style.text_styles = [
                (TextStyle::Heading, FontId::proportional(HEADING)),
                (TextStyle::Body, FontId::proportional(BODY)),
                (TextStyle::Button, FontId::proportional(BODY)),
                (TextStyle::Small, FontId::proportional(SMALL)),
                (TextStyle::Monospace, FontId::monospace(SMALL)),
            ]
            .into();
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(14.0, 7.0);
            style.spacing.interact_size.y = 34.0;
            style.spacing.window_margin = egui::Margin::same(20);
            let v: &mut Visuals = &mut style.visuals;
            v.panel_fill = p.ground;
            v.window_fill = p.ground;
            v.window_stroke = Stroke::new(1.0, p.line);
            v.extreme_bg_color = p.field;
            v.override_text_color = Some(p.text);
            v.hyperlink_color = p.blue;
            v.selection.bg_fill = p.blue.gamma_multiply(0.35);
            v.selection.stroke = Stroke::new(2.0, p.blue);
            let radius = CornerRadius::same(5);
            for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
                w.corner_radius = radius;
                w.weak_bg_fill = p.field;
                w.bg_fill = p.field;
                w.bg_stroke = Stroke::new(1.0, p.quiet.gamma_multiply(0.75));
                w.fg_stroke = Stroke::new(1.5, p.text);
                w.expansion = 0.0;
            }
            v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.quiet);
            v.widgets.active.bg_stroke = Stroke::new(2.0, p.blue);
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
        });
    }
}

/// Follows the desktop's light or dark setting. The window library does not
/// learn it under Wayland, so it is asked from the desktop portal.
pub fn follow_desktop(ctx: egui::Context) {
    std::thread::spawn(move || {
        if let Err(e) = watch(&ctx) {
            eprintln!("Masaüstü teması okunamadı: {e}");
        }
    });
}

fn watch(ctx: &egui::Context) -> zbus::Result<()> {
    const SPACE: &str = "org.freedesktop.appearance";
    let apply = |key: &str, value: zbus::zvariant::Value| {
        match key {
            // 1 asks for dark; 0 has no wish and 2 asks for light.
            "color-scheme" => ctx.set_theme(if u32::try_from(value).unwrap_or(0) == 1 { Theme::Dark } else { Theme::Light }),
            "accent-color" => {
                let given = <(f64, f64, f64)>::try_from(value).ok().and_then(color::from_portal);
                set_accent(ctx, foxai_update_core::look::accent_now(given).unwrap_or(0x146BC0));
            }
            _ => return,
        }
        ctx.request_repaint();
    };
    let bus = zbus::blocking::Connection::session()?;
    let portal = zbus::blocking::Proxy::new(
        &bus,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
    )?;
    // Listen first, so that no change falls in between.
    let changes = portal.receive_signal("SettingChanged")?;
    for key in ["color-scheme", "accent-color"] {
        // Older portals know no accent.
        if let Ok(now) = portal.call::<_, _, zbus::zvariant::OwnedValue>("ReadOne", &(SPACE, key)) {
            apply(key, now.into());
        }
    }
    for change in changes {
        let body = change.body();
        let (space, key, value): (String, String, zbus::zvariant::Value) = body.deserialize()?;
        if space == SPACE {
            apply(&key, value);
        }
    }
    Ok(())
}

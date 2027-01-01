//! The user's accent colour, made readable on our grounds.

/// 0xRRGGBB
pub type Rgb = u32;

fn parts(c: Rgb) -> [f64; 3] {
    [16, 8, 0].map(|shift| f64::from((c >> shift) & 255) / 255.0)
}

fn join(c: [f64; 3]) -> Rgb {
    c.iter().fold(0, |all, v| (all << 8) | (v.clamp(0.0, 1.0) * 255.0).round() as u32)
}

fn light(c: Rgb) -> f64 {
    let [r, g, b] = parts(c).map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Contrast as WCAG counts it, from 1 to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (light(a) + 0.05, light(b) + 0.05);
    a.max(b) / a.min(b)
}

pub fn mix(a: Rgb, b: Rgb, part: f64) -> Rgb {
    let (a, b) = (parts(a), parts(b));
    join([0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * part))
}

/// The accent, darker or lighter until text in it can be read on `ground`.
pub fn readable(accent: Rgb, ground: Rgb) -> Rgb {
    let end = if light(ground) > 0.18 { 0x000000 } else { 0xFFFFFF };
    (0..=20).map(|step| mix(accent, end, f64::from(step) / 20.0)).find(|c| contrast(*c, ground) >= 4.5).unwrap_or(end)
}

/// Black or white, whichever is easier to read on `ground`.
pub fn text_on(ground: Rgb) -> Rgb {
    const DARK: Rgb = 0x0E1A26;
    if contrast(0xFFFFFF, ground) >= contrast(DARK, ground) { 0xFFFFFF } else { DARK }
}

/// "#RRGGBB"
pub fn parse(text: &str) -> Option<Rgb> {
    let digits = text.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    Rgb::from_str_radix(digits, 16).ok()
}

/// From the three numbers of the desktop portal, which says "none" with
/// numbers outside of 0 to 1.
pub fn from_portal(c: (f64, f64, f64)) -> Option<Rgb> {
    let c = [c.0, c.1, c.2];
    c.iter().all(|v| (0.0..=1.0).contains(v)).then(|| join(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_contrasts() {
        assert!((contrast(0, 0xFFFFFF) - 21.0).abs() < 0.01);
        assert_eq!(contrast(0x146BC0, 0x146BC0), 1.0);
    }

    #[test]
    fn every_accent_becomes_readable() {
        for accent in [0xFFFF00, 0x000000, 0xFFFFFF, 0x3DAEE9, 0xFF00FF, 0x146BC0, 0x808080] {
            for ground in [0xF7F9FB, 0x1B222B, 0x151B22, 0xE9EFF5] {
                let c = readable(accent, ground);
                assert!(contrast(c, ground) >= 4.5, "{accent:06x} {ground:06x}");
                assert!(contrast(text_on(c), c) >= 4.5, "{c:06x}");
            }
        }
        assert_eq!(readable(0x146BC0, 0xF7F9FB), 0x146BC0);
    }

    #[test]
    fn colours_are_read_strictly() {
        assert_eq!(parse("#146BC0"), Some(0x146BC0));
        for bad in ["146BC0", "#146BC", "#146BC0F", "#14 BC0", "#+146BC", ""] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert_eq!(from_portal((1.0, 0.0, 0.0)), Some(0xFF0000));
        assert_eq!(from_portal((f64::NAN, 0.0, 0.0)), None);
        assert_eq!(from_portal((-1.0, 0.0, 0.0)), None);
    }
}

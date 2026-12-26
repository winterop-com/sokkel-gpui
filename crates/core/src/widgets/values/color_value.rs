//! Colors as text and as hue, saturation and value, for the color field and its picker.

/// A color as hue (0 to 360), saturation and value (each 0 to 1), the space a picker moves through.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

/// The color in `text` as `#rrggbb` in lower case, or `None` if it is not a color. It reads `#rgb`, `#rrggbb` (the `#`
/// is optional) and `rgb(r, g, b)`, as the web's `readColor` does.
pub fn read_color(text: &str) -> Option<String> {
    let typed = text.trim().to_lowercase();
    let hex = typed.strip_prefix('#').unwrap_or(&typed);
    if (hex.len() == 3 || hex.len() == 6) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        let full: String = if hex.len() == 3 {
            hex.chars().flat_map(|c| [c, c]).collect()
        } else {
            hex.to_owned()
        };
        return Some(format!("#{full}"));
    }
    let inner = typed.strip_prefix("rgb(")?.strip_suffix(')')?;
    let channels: Vec<u32> = inner
        .split([',', ' '])
        .filter(|part| !part.is_empty())
        .map(|part| {
            (part.len() <= 3 && part.chars().all(|c| c.is_ascii_digit()))
                .then(|| part.parse::<u32>().ok())
                .flatten()
        })
        .collect::<Option<Vec<u32>>>()?;
    match channels[..] {
        [r, g, b] if r <= 255 && g <= 255 && b <= 255 => Some(format!("#{r:02x}{g:02x}{b:02x}")),
        _ => None,
    }
}

/// The color in `text` with its alpha, as `#rrggbbaa` in lower case, or `None` if it is not a color. It does the same
/// as the web's `readColor` with `alpha`.
///
/// It reads all the forms of [`read_color`], and also `#rgba`, `#rrggbbaa`, `rgba(r, g, b, a)` and `rgb(r g b / a)`.
/// The alpha is a fraction or a percent. A color without an alpha is opaque.
pub fn read_color_alpha(text: &str) -> Option<String> {
    let typed = text.trim().to_lowercase();
    let hex = typed.strip_prefix('#').unwrap_or(&typed);
    if matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        let full: String = if hex.len() <= 4 {
            hex.chars().flat_map(|c| [c, c]).collect()
        } else {
            hex.to_owned()
        };
        let opaque = if full.len() == 6 { "ff" } else { "" };
        return Some(format!("#{full}{opaque}"));
    }
    let (name, rest) = typed.split_once('(')?;
    if name != "rgb" && name != "rgba" {
        return None;
    }
    let inner = rest.strip_suffix(')')?.trim();
    let (channels, opacity): (Vec<&str>, Option<&str>) = if inner.contains(',') {
        let mut parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        let opacity = (parts.len() == 4).then(|| parts.pop()).flatten();
        (parts, opacity)
    } else {
        let mut halves = inner.split('/');
        let channels = halves.next()?.split_whitespace().collect();
        let opacity = halves.next().map(str::trim);
        if halves.next().is_some() {
            return None;
        }
        (channels, opacity)
    };
    let channels = channels
        .iter()
        .map(|part| {
            (part.len() <= 3 && !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
                .then(|| part.parse::<u32>().ok())
                .flatten()
                .filter(|v| *v <= 255)
        })
        .collect::<Option<Vec<u32>>>()?;
    let [r, g, b] = channels[..] else { return None };
    let alpha = match opacity {
        None => 1.0,
        Some(text) => read_opacity(text)?,
    };
    Some(with_alpha(&format!("#{r:02x}{g:02x}{b:02x}"), alpha))
}

/// An alpha written as a fraction (`0.4`) or a percent (`40%`), within 0 and 1.
fn read_opacity(text: &str) -> Option<f32> {
    let value = match text.strip_suffix('%') {
        Some(percent) => percent.parse::<f32>().ok()? / 100.0,
        None if text.chars().all(|c| c.is_ascii_digit() || c == '.') => text.parse::<f32>().ok()?,
        None => return None,
    };
    (0.0..=1.0).contains(&value).then_some(value)
}

/// A `#rrggbbaa` color's alpha, 0 to 1; 1 for a color written without one.
pub(crate) fn alpha_of(hex: &str) -> f32 {
    if hex.len() == 9 {
        f32::from(u8::from_str_radix(&hex[7..9], 16).unwrap_or(255)) / 255.0
    } else {
        1.0
    }
}

/// A color with its alpha set: `#rrggbbaa` from a `#rrggbb` or `#rrggbbaa` one.
pub(crate) fn with_alpha(hex: &str, alpha: f32) -> String {
    format!("{}{:02x}", &hex[..7], (alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// A `#rrggbb` color in hue, saturation and value.
pub(crate) fn to_hsv(hex: &str) -> Hsv {
    let channel = |at: usize| f32::from(u8::from_str_radix(&hex[at..at + 2], 16).unwrap_or(0)) / 255.0;
    let (r, g, b) = (channel(1), channel(3), channel(5));
    let max = r.max(g).max(b);
    let range = max - r.min(g).min(b);
    let mut h = 0.0;
    if range > 0.0 {
        h = if max == r {
            ((g - b) / range) % 6.0
        } else if max == g {
            (b - r) / range + 2.0
        } else {
            (r - g) / range + 4.0
        };
    }
    Hsv {
        h: (h * 60.0 + 360.0) % 360.0,
        s: if max == 0.0 { 0.0 } else { range / max },
        v: max,
    }
}

/// A hue, saturation and value as `#rrggbb`.
pub(crate) fn from_hsv(hsv: Hsv) -> String {
    let at = |n: f32| {
        let k = (n + hsv.h / 60.0) % 6.0;
        ((hsv.v - hsv.v * hsv.s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u8
    };
    format!("#{:02x}{:02x}{:02x}", at(5.0), at(3.0), at(1.0))
}

/// The color with the hue and the saturation `kept` had, where it has none of its own: a gray has no
/// hue, and black no saturation either.
pub(crate) fn with_kept(color: Hsv, kept: Hsv) -> Hsv {
    if color.v == 0.0 {
        Hsv { v: 0.0, ..kept }
    } else if color.s == 0.0 {
        Hsv { h: kept.h, ..color }
    } else {
        color
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_read_as_the_web_reads_them() {
        assert_eq!(read_color("#1A8"), Some("#11aa88".into()));
        assert_eq!(read_color("006aa0"), Some("#006aa0".into()));
        assert_eq!(read_color("rgb(0, 106, 160)"), Some("#006aa0".into()));
        assert_eq!(read_color("rgb(0 106 160)"), Some("#006aa0".into()));
        assert_eq!(read_color("rgb(256, 0, 0)"), None);
        assert_eq!(read_color("teal"), None);
        assert_eq!(read_color("#12345"), None);
    }

    #[test]
    fn colors_with_alpha_are_read_as_the_web_reads_them() {
        assert_eq!(read_color_alpha("#1a8"), Some("#11aa88ff".into()));
        assert_eq!(read_color_alpha("#1a88"), Some("#11aa8888".into()));
        assert_eq!(read_color_alpha("#006aa066"), Some("#006aa066".into()));
        assert_eq!(read_color_alpha("rgba(0, 106, 160, 0.4)"), Some("#006aa066".into()));
        assert_eq!(read_color_alpha("rgb(0 106 160 / 40%)"), Some("#006aa066".into()));
        assert_eq!(read_color_alpha("rgb(0 106 160 / 2)"), None);
        assert_eq!(with_alpha("#006aa0", 0.4), "#006aa066");
        assert!((alpha_of("#006aa066") - 0.4).abs() < 0.01);
        assert_eq!(alpha_of("#006aa0"), 1.0);
    }

    #[test]
    fn hsv_goes_there_and_back() {
        for hex in ["#006aa0", "#c92f33", "#ffffff", "#000000", "#7f7f7f"] {
            assert_eq!(from_hsv(to_hsv(hex)), hex);
        }
        assert_eq!(
            from_hsv(Hsv {
                h: 120.0,
                s: 1.0,
                v: 1.0
            }),
            "#00ff00"
        );
    }

    #[test]
    fn a_gray_keeps_the_hue_it_came_from() {
        let kept = Hsv {
            h: 200.0,
            s: 0.6,
            v: 0.4,
        };
        assert_eq!(with_kept(to_hsv("#000000"), kept), Hsv { v: 0.0, ..kept });
        assert_eq!(
            with_kept(to_hsv("#ffffff"), kept),
            Hsv {
                h: 200.0,
                s: 0.0,
                v: 1.0
            }
        );
        assert_eq!(with_kept(to_hsv("#00ff00"), kept).h, 120.0);
    }
}

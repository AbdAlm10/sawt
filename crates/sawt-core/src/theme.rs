//! Colour themes. A theme is one accent and one companion colour; everything else is derived from
//! them, with contrast checked, so a colour the user picks freely can never make text unreadable.
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub f32, pub f32, pub f32);

pub struct Preset {
    pub id: &'static str,
    pub accent: &'static str,
    pub second: &'static str,
}

pub const PRESETS: &[Preset] = &[
    Preset { id: "qashani", accent: "#3ccfc0", second: "#4f8bff" },
    Preset { id: "nili", accent: "#6ea8ff", second: "#a583ff" },
    Preset { id: "banafsaj", accent: "#b9a0ff", second: "#ff8fcf" },
    Preset { id: "ward", accent: "#ff8fb1", second: "#ffb38a" },
    Preset { id: "anbar", accent: "#ffb85c", second: "#ff7a59" },
    Preset { id: "zaytoun", accent: "#a9cf6a", second: "#3fc79a" },
    Preset { id: "hibr", accent: "#dfe6e6", second: "#8fa0a3" },
];

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Colors {
    pub ground: String,
    pub raise: String,
    pub field: String,
    pub ink: String,
    pub dim: String,
    pub accent: String,
    pub second: String,
    pub on_accent: String,
    pub bad: String,
}

impl Rgb {
    pub fn parse(s: &str) -> Option<Self> {
        let h = s.strip_prefix('#')?;
        if h.len() != 6 || !h.is_ascii() {
            return None;
        }
        let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|v| v as f32 / 255.0);
        Some(Self(c(0)?, c(2)?, c(4)?))
    }

    fn hex(self) -> String {
        let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", c(self.0), c(self.1), c(self.2))
    }

    pub fn mix(self, o: Self, k: f32) -> Self {
        let m = |a: f32, b: f32| a + (b - a) * k;
        Self(m(self.0, o.0), m(self.1, o.1), m(self.2, o.2))
    }

    fn luminance(self) -> f32 {
        let l = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * l(self.0) + 0.7152 * l(self.1) + 0.0722 * l(self.2)
    }

    pub fn contrast(self, o: Self) -> f32 {
        let (a, b) = (self.luminance(), o.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Moves towards `goal` just far enough to be readable on `ground`.
    fn readable(self, ground: Self, goal: Self, ratio: f32) -> Self {
        (0..=20).map(|i| self.mix(goal, i as f32 / 20.0)).find(|c| c.contrast(ground) >= ratio).unwrap_or(goal)
    }

    /// A neighbouring hue of similar strength.
    fn companion(self) -> Self {
        // Rotation around the grey axis; 45 degrees keeps the pair related.
        let (s, c) = 45f32.to_radians().sin_cos();
        let (k, r) = ((1.0 - c) / 3.0, s / 3f32.sqrt());
        let Self(x, y, z) = self;
        let turn = |a: f32, b: f32, d: f32| (a * (c + k) + b * (k - r) + d * (k + r)).clamp(0.0, 1.0);
        Self(turn(x, y, z), turn(y, z, x), turn(z, x, y))
    }
}

const WHITE: Rgb = Rgb(1.0, 1.0, 1.0);
const BLACK: Rgb = Rgb(0.0, 0.0, 0.0);

/// `palette` is a preset id, or "custom" to use `custom` (a #rrggbb colour).
pub fn resolve(light: bool, palette: &str, custom: &str) -> Colors {
    let preset = PRESETS.iter().find(|p| p.id == palette).unwrap_or(&PRESETS[0]);
    let (accent, second) = match Rgb::parse(custom).filter(|_| palette == "custom") {
        Some(c) => (c, c.companion()),
        None => (Rgb::parse(preset.accent).unwrap_or(WHITE), Rgb::parse(preset.second).unwrap_or(WHITE)),
    };
    let grey = |v: f32| Rgb(v, v * 1.02, v * 1.03);
    // The theme colour whispers through the neutrals, so the whole window belongs together.
    let tint = |v: f32, k: f32| grey(v).mix(accent, k);
    let (ground, raise, field, ink) = if light {
        (tint(0.955, 0.035), WHITE, WHITE, tint(0.07, 0.06))
    } else {
        (tint(0.036, 0.035), tint(0.066, 0.05), tint(0.05, 0.045), tint(0.95, 0.04))
    };
    let towards = if light { BLACK } else { WHITE };
    let accent = accent.readable(ground, towards, 4.5);
    let on_accent = if accent.contrast(BLACK) > accent.contrast(WHITE) { ground.mix(BLACK, 0.4) } else { WHITE };
    let on_accent = if on_accent.contrast(accent) >= 4.5 { on_accent } else if accent.contrast(BLACK) > accent.contrast(WHITE) { BLACK } else { WHITE };
    Colors {
        ground: ground.hex(),
        raise: raise.hex(),
        field: field.hex(),
        ink: ink.hex(),
        dim: grey(0.5).mix(accent, 0.12).readable(ground, towards, 5.0).hex(),
        accent: accent.hex(),
        second: second.readable(ground, towards, 4.0).hex(),
        on_accent: on_accent.hex(),
        bad: Rgb(1.0, 0.45, 0.35).readable(ground, towards, 4.5).hex(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_colour_gives_a_readable_theme() {
        let mut picks: Vec<(&str, String)> = PRESETS.iter().map(|p| (p.id, String::new())).collect();
        for c in ["#000000", "#ffffff", "#ff0000", "#0000ff", "#ffff00", "#808080", "#123456"] {
            picks.push(("custom", c.into()));
        }
        for light in [false, true] {
            for (id, custom) in &picks {
                let c = resolve(light, id, custom);
                let ratio = |a: &str, b: &str| Rgb::parse(a).unwrap().contrast(Rgb::parse(b).unwrap());
                assert!(ratio(&c.ink, &c.ground) > 12.0, "{id} {custom} ink");
                assert!(ratio(&c.dim, &c.ground) >= 4.5, "{id} {custom} dim {}", ratio(&c.dim, &c.ground));
                assert!(ratio(&c.accent, &c.ground) >= 4.4, "{id} {custom} accent");
                assert!(ratio(&c.on_accent, &c.accent) >= 4.4, "{id} {custom} button {}", ratio(&c.on_accent, &c.accent));
            }
        }
    }

    #[test]
    fn nonsense_falls_back() {
        assert_eq!(resolve(false, "custom", "#zzzzzz"), resolve(false, "qashani", ""));
        assert_eq!(resolve(false, "gone", ""), resolve(false, "qashani", ""));
        assert!(Rgb::parse("#ش23456").is_none());
    }
}

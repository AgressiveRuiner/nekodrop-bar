//! Colours of the active WinRust style. Taken from Leveler (`theme.rs`, `look.rs`); the palettes and
//! colour rules follow `common/src/style` of WinRust (MIT OR Apache-2.0, https://github.com/HuhDept/WinRust).

use std::path::PathBuf;

use windows::Win32::Foundation::COLORREF;

pub fn rgb(value: u32) -> COLORREF {
    COLORREF(((value & 0xFF) << 16) | (value & 0xFF00) | ((value >> 16) & 0xFF))
}

/// `a` moved towards `b` by the share `t`.
pub fn mix(a: u32, b: u32, t: f64) -> u32 {
    let channel = |shift: u32| {
        let part = |c: u32| f64::from((c >> shift) & 0xFF);
        ((part(a) + (part(b) - part(a)) * t).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

fn luma(color: u32) -> f64 {
    let part = |shift: u32| f64::from((color >> shift) & 0xFF);
    0.299 * part(16) + 0.587 * part(8) + 0.114 * part(0)
}

/// WCAG contrast of two colours, from 1 to 21.
fn contrast(a: u32, b: u32) -> f64 {
    let bright = |c: u32| {
        let part = |shift: u32| {
            let v = f64::from((c >> shift) & 0xFF) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0) + 0.05
    };
    let (a, b) = (bright(a), bright(b));
    a.max(b) / a.min(b)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub bg: u32,
    pub accent: u32,
    pub text: u32,
    pub dim: u32,
    /// Text on top of the accent.
    pub on_accent: u32,
    pub card: u32,
    pub edge: u32,
    pub lit: u32,
    pub light: bool,
    pub square: bool,
}

/// Name, light, white ink on the accent, [background, accent, text, dimmed text].
type Preset = (&'static str, bool, bool, [u32; 4]);

const PRESETS: [Preset; 14] = [
    ("normal", false, false, [0x161618, 0x0A84FF, 0xF5F5F7, 0x8E8E93]),
    ("terminal", false, false, [0x080B09, 0x4ADE80, 0xCCE8D4, 0x62846C]),
    ("dock", false, false, [0x111219, 0x7C86FF, 0xF0F1F6, 0x8A8EA0]),
    ("tiling", false, false, [0x101114, 0xF5B652, 0xE0E2E7, 0x787D8A]),
    ("road", true, true, [0xF7F5F0, 0xB08634, 0x1C1A16, 0x7C7568]),
    ("ruby", false, true, [0x1A070D, 0xE83454, 0xFCEEF1, 0xB27E8B]),
    ("win98", true, true, [0xC0C0C0, 0x000080, 0x000000, 0x404040]),
    ("win7", false, false, [0x263E5C, 0x70C8FF, 0xFFFFFF, 0xB8C9DE]),
    ("win7-dark", false, false, [0x12141A, 0x589CFF, 0xF3F5F9, 0x969EAE]),
    ("win11-light", true, true, [0xF3F3F3, 0x0067C0, 0x1A1A1A, 0x616161]),
    ("win11-dark", false, false, [0x202020, 0x60CDFF, 0xFFFFFF, 0x9D9D9D]),
    ("oxid", false, true, [0x1E1E20, 0x0A84FF, 0xF2F2F7, 0x98989E]),
    ("sakura", true, true, [0xFDF0F5, 0xD63379, 0x3A1828, 0x8E5C70]),
    ("lagoon", false, false, [0x061E22, 0x2DD4BF, 0xE2FAF7, 0x80B0B2]),
];

impl Theme {
    fn build(style: &str, colors: &str) -> Self {
        let style = style.trim().to_ascii_lowercase();
        let (name, light, white_ink, [mut bg, mut accent, mut text, mut dim]) =
            *PRESETS.iter().find(|p| p.0 == style).unwrap_or(&PRESETS[0]);
        let custom = |key: &str| {
            let (_, v) = colors.split(['\n', ';']).filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key)?;
            u32::from_str_radix(v.trim(), 16).ok().filter(|v| *v <= 0xFF_FFFF)
        };
        let own = (custom("bg"), custom("text"));
        bg = own.0.unwrap_or(bg);
        text = own.1.unwrap_or(text);
        accent = custom("accent").unwrap_or(accent);
        if own != (None, None) {
            dim = mix(bg, text, 0.55);
        }
        dim = custom("dim").unwrap_or(dim);
        let card = if light { 0xFF_FFFF } else { mix(bg, text, 0.06) };
        Self {
            bg,
            accent,
            text,
            dim,
            on_accent: if white_ink || luma(accent) < 90.0 { 0xFF_FFFF } else { bg },
            card,
            edge: if light { mix(bg, dim, 0.3) } else { mix(card, text, 0.07) },
            lit: mix(card, accent, 0.2),
            light,
            square: matches!(name, "terminal" | "win98"),
        }
    }

    pub fn current() -> Self {
        let dir = PathBuf::from(std::env::var_os("ProgramData").unwrap_or_default()).join("WinRust");
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
        Self::build(&read("style.txt"), &read("colors.txt"))
    }

    /// The same colours with more contrast, for windows with text: the panel and the menu.
    pub fn window(self) -> Self {
        let card = if self.light { self.card } else { mix(self.bg, self.text, 0.09) };
        let dim = (0..=10).map(|i| mix(self.dim, self.text, f64::from(i) / 10.0));
        Self { card, dim: { dim }.find(|c| contrast(*c, card) >= 7.0).unwrap_or(self.text), ..self }
    }

    /// A track under a progress bar.
    pub fn track(&self) -> u32 {
        mix(self.card, self.text, 0.12)
    }

    /// The halo WinRust draws around what is under the pointer.
    pub fn halo(&self) -> u32 {
        mix(mix(self.bg, self.text, 0.06), self.text, 0.14)
    }

    /// The same look as a nekodrop theme pack (`.nekotheme`, schema 3).
    pub fn nekotheme(&self) -> String {
        let hex = |c: u32| format!("#{c:06X}");
        let radius = |r: i32| if self.square { 0 } else { r };
        let (ok, bad) = if self.light { (0x1A7F37, 0xC42B1C) } else { (0x4ADE80, 0xFF6B7A) };
        let colors = [
            ("MicaSolid", self.bg),
            ("Card", self.card),
            ("CardHover", mix(self.card, self.text, 0.05)),
            ("DialogSurface", self.card),
            ("RadarBg", mix(self.bg, self.card, 0.5)),
            ("AccentSubtle", self.lit),
            ("Highlight", self.lit),
            ("Text", self.text),
            ("Text2", mix(self.dim, self.text, 0.45)),
            ("Text3", self.dim),
            ("Border", self.edge),
            ("BorderStrong", mix(self.edge, self.text, 0.12)),
            ("Frame", self.edge),
            ("Success", ok),
            ("SuccessBg", mix(self.card, ok, 0.16)),
            ("Error", bad),
        ]
        .map(|(name, c)| format!("\"{name}\": \"{}\"", hex(c)))
        .join(", ");
        let accent = hex(self.accent);
        // WinRust has one look whatever Windows' light/dark setting is, so both halves are the same.
        format!(
            r#"{{
  "schemaVersion": 3,
  "id": "winrust-bar",
  "name": {{ "en": "WinRust", "zh": "WinRust" }},
  "author": "AgressiveRuiner",
  "version": "1.0.0",
  "accent": {{ "light": "{accent}", "dark": "{accent}", "lightOn": "{on}", "darkOn": "{on}" }},
  "chrome": {{ "backdrop": "solid", "corners": "{corners}" }},
  "light": {{ "colors": {{ {colors} }} }},
  "dark": {{ "colors": {{ {colors} }} }},
  "shape": {{
    "card": {{ "radius": {card}, "border": 1, "borderColor": "@Border" }},
    "plate": {{ "radius": {card} }},
    "button": {{ "radius": {button} }},
    "input": {{ "radius": {button} }},
    "popup": {{ "radius": {card}, "border": 1, "borderColor": "@Border" }}
  }},
  "radar": {{ "shape": "circle", "line": "solid", "rings": 3, "color": "@Accent", "opacity": 0.35 }},
  "text": {{ "font": "Segoe UI" }}
}}
"#,
            on = hex(self.on_accent),
            corners = if self.square { "square" } else { "round" },
            card = radius(10),
            button = radius(8),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_style_and_custom_colours() {
        let t = Theme::build("dock\n", "");
        assert_eq!((t.bg, t.accent, t.card, t.lit), (0x111219, 0x7C86FF, 0x1E1F26, 0x313451));
        assert_eq!(Theme::build("dock", "accent=FF0000;bg=zzz").accent, 0xFF0000);
        assert_eq!(Theme::build("???", "").bg, 0x161618);
        assert_eq!(rgb(0x112233).0, 0x332211);
    }

    #[test]
    fn every_style_makes_a_readable_pack() {
        for (name, ..) in PRESETS {
            let t = Theme::build(name, "");
            let pack = t.nekotheme();
            assert_eq!(pack.matches('{').count(), pack.matches('}').count(), "{name}");
            assert!((luma(t.text) - luma(t.card)).abs() > 100.0, "{name}");
            let w = t.window();
            assert!(w.dim == w.text || contrast(w.dim, w.card) >= 7.0, "{name}");
        }
    }
}

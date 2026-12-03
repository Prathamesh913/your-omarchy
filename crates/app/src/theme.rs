//! Colors come from the theme the user is running right now, so Wrapped looks
//! like their rice instead of a brand.

use std::collections::HashMap;

use gpui::{rgb, Rgba};
use your_omarchy_core::paths::Paths;

#[derive(Debug, Clone)]
pub struct Palette {
    values: HashMap<String, u32>,
}

const FALLBACK: [(&str, u32); 12] = [
    ("background", 0x060b1e),
    ("darker_background", 0x030610),
    ("dark_background", 0x040816),
    ("lighter_background", 0x131a3a),
    ("foreground", 0xffcead),
    ("dark_foreground", 0x6d7db6),
    ("accent", 0x7d82d9),
    ("red", 0xed5b5a),
    ("orange", 0xeb8b54),
    ("yellow", 0xe9bb4f),
    ("green", 0x92a593),
    ("cyan", 0xa3bfd1),
];

impl Palette {
    pub fn load(paths: &Paths) -> Self {
        let raw = std::fs::read_to_string(
            paths
                .home
                .join(".local/state/omarchy/current/theme/colors.toml"),
        )
        .unwrap_or_default();
        Self::parse(&raw)
    }

    pub fn parse(raw: &str) -> Self {
        let mut values = HashMap::new();
        for line in raw.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim().trim_matches('"');
            if let Some(hex) = value.strip_prefix('#') {
                if let Ok(rgb) = u32::from_str_radix(hex, 16) {
                    values.insert(key.to_string(), rgb);
                }
            }
        }
        Self { values }
    }

    fn get(&self, key: &str) -> u32 {
        self.values
            .get(key)
            .copied()
            .or_else(|| FALLBACK.iter().find(|(k, _)| *k == key).map(|(_, v)| *v))
            .unwrap_or(0xffffff)
    }

    pub fn background(&self) -> Rgba {
        rgb(self.get("background"))
    }

    /// Light themes need a much lighter hand with the aurora; otherwise the
    /// colour washes turn the page into grey mud.
    pub fn is_light(&self) -> bool {
        let value = self.get("background");
        let channel = |shift: u32| ((value >> shift) & 0xff) as f32 / 255.0;
        let linear = |channel: f32| {
            if channel <= 0.03928 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        let luminance = 0.2126 * linear(channel(16))
            + 0.7152 * linear(channel(8))
            + 0.0722 * linear(channel(0));
        luminance > 0.5
    }

    pub fn surface(&self) -> Rgba {
        rgb(self.get("lighter_background"))
    }

    pub fn foreground(&self) -> Rgba {
        rgb(self.get("foreground"))
    }

    pub fn muted(&self) -> Rgba {
        rgb(self.get("dark_foreground"))
    }

    /// Raw `0xRRGGBB`, for the SVG share card.
    pub fn hex(&self, key: &str) -> u32 {
        self.get(key)
    }

    pub fn accent(&self) -> Rgba {
        rgb(self.get("accent"))
    }

    /// The six colours the deck cycles through, one per slide.
    pub fn hue_hex(&self, index: usize) -> u32 {
        const KEYS: [&str; 6] = ["accent", "orange", "green", "cyan", "yellow", "red"];
        self.get(KEYS[index % KEYS.len()])
    }

    /// One hue per slide, so the deck cycles instead of repeating itself.
    pub fn hue(&self, index: usize) -> Rgba {
        rgb(self.hue_hex(index))
    }

    /// Any palette colour with an alpha channel, for the ambient mesh and
    /// heatmap ghosting.
    pub fn tint_alpha(&self, key: &str, alpha: f32) -> Rgba {
        let alpha = (alpha.clamp(0.0, 1.0) * 255.0) as u32;
        gpui::rgba((self.get(key) << 8) | alpha)
    }

    /// Accent with an alpha channel, for heatmap cells and ghost numerals.
    pub fn accent_alpha(&self, alpha: f32) -> Rgba {
        self.tint_alpha("accent", alpha)
    }

    pub fn surface_alpha(&self, alpha: f32) -> Rgba {
        self.tint_alpha("lighter_background", alpha)
    }

    pub fn background_alpha(&self, alpha: f32) -> Rgba {
        self.tint_alpha("background", alpha)
    }

    pub fn hue_alpha(&self, index: usize, alpha: f32) -> Rgba {
        const KEYS: [&str; 6] = ["accent", "orange", "green", "cyan", "yellow", "red"];
        self.tint_alpha(KEYS[index % KEYS.len()], alpha)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_omarchy_colors_toml() {
        let palette = Palette::parse(
            "mode = \"dark\"\n\naccent = \"#7d82d9\"\nbackground = \"#060B1E\"\nforeground = \"#ffcead\"\n",
        );
        assert_eq!(palette.get("accent"), 0x7d82d9);
        assert_eq!(palette.get("background"), 0x060b1e);
        assert_eq!(palette.get("missing"), 0xffffff);
    }

    #[test]
    fn detects_light_themes() {
        let light = Palette::parse("background = \"#f4efe6\"\n");
        let dark = Palette::parse("background = \"#0c0b0c\"\n");
        assert!(light.is_light());
        assert!(!dark.is_light());
    }

    #[test]
    fn falls_back_when_theme_is_missing() {
        let palette = Palette::parse("");
        assert_eq!(palette.get("background"), 0x060b1e);
    }

    #[test]
    fn keeps_palette_tones_available_as_tints() {
        let palette = Palette::parse("accent = \"#7d82d9\"\nlighter_background = \"#131a3a\"\n");
        assert_eq!(u32::from(palette.accent_alpha(1.0)), 0x7d82d9ff);
        assert_eq!(u32::from(palette.surface_alpha(0.0)), 0x131a3a00);
        assert_eq!(u32::from(palette.hue_alpha(0, 1.0)), 0x7d82d9ff);
        assert_eq!(palette.hue_hex(0), 0x7d82d9);
    }
}

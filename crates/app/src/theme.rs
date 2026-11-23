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

    /// One hue per slide, so the deck cycles instead of repeating itself.
    pub fn hue(&self, index: usize) -> Rgba {
        const KEYS: [&str; 6] = ["accent", "orange", "green", "cyan", "yellow", "red"];
        rgb(self.get(KEYS[index % KEYS.len()]))
    }

    /// Accent with an alpha channel, for heatmap cells and ghost numerals.
    pub fn accent_alpha(&self, alpha: f32) -> Rgba {
        gpui::rgba((self.get("accent") << 8) | ((alpha.clamp(0.0, 1.0) * 255.0) as u32))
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
    fn falls_back_when_theme_is_missing() {
        let palette = Palette::parse("");
        assert_eq!(palette.get("background"), 0x060b1e);
    }
}

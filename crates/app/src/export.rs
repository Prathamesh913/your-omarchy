//! Share cards, drawn as SVG and rasterised with `rsvg-convert` when available.
//! One for the year (`Wrapped`) and one for any week or month.

use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::{Datelike, Local};
use your_omarchy_core::text::{span_minutes, span_seconds, thousands};
use your_omarchy_core::{PeriodSummary, Wrapped};

use crate::slides;
use crate::theme::Palette;

const W: u32 = 1080;
const H: u32 = 1350;

pub fn write(wrapped: &Wrapped, palette: &Palette, out: &Path) -> Result<PathBuf, String> {
    finalize(render_year(wrapped, palette), out)
}

pub fn write_period(
    summary: &PeriodSummary,
    palette: &Palette,
    out: &Path,
) -> Result<PathBuf, String> {
    finalize(render_period(summary, palette), out)
}

fn finalize(svg: String, out: &Path) -> Result<PathBuf, String> {
    let svg_path = out.with_extension("svg");
    std::fs::write(&svg_path, svg).map_err(|error| error.to_string())?;

    let png_path = out.with_extension("png");
    let converted = Command::new("rsvg-convert")
        .args([
            "-w",
            &W.to_string(),
            "-h",
            &H.to_string(),
            "-o",
            png_path.to_str().unwrap_or(""),
            svg_path.to_str().unwrap_or(""),
        ])
        .status()
        .map(|status| status.success())
        .unwrap_or(false);

    Ok(if converted { png_path } else { svg_path })
}

fn render_year(wrapped: &Wrapped, palette: &Palette) -> String {
    let year = Local::now().year();
    let colors = Colors::new(palette);
    let name = slides::user_name();
    let days = wrapped.days_since_install().unwrap_or_default();

    let mut rows: Vec<(String, String)> = vec![
        ("Days on Omarchy".into(), days.to_string()),
        (
            "Packages installed".into(),
            thousands(wrapped.pacman.installs as u64),
        ),
        (
            "Plugins authored".into(),
            wrapped.plugins.authored.len().to_string(),
        ),
    ];
    if wrapped.git.commits > 0 {
        rows.push((
            "Commits written".into(),
            thousands(wrapped.git.commits as u64),
        ));
    }
    if wrapped.screen.total_minutes > 0 {
        rows.push((
            "Screen time tracked".into(),
            span_minutes(wrapped.screen.total_minutes),
        ));
    }

    card(
        &colors,
        &format!("OMARCHY WRAPPED {year}"),
        &year.to_string(),
        &format!("{days} days of Omarchy. The receipts."),
        &name,
        &rows,
        &host(&wrapped.hostname),
    )
}

fn render_period(summary: &PeriodSummary, palette: &Palette) -> String {
    let colors = Colors::new(palette);
    let period = summary.period;
    let badge = format!(
        "{} of {} days measured",
        summary.measured_days,
        summary.days.len()
    );

    let rows = vec![
        (
            "Focused time".to_string(),
            if summary.focus_total < 60 {
                if summary.focus_total > 0 {
                    "<1m".into()
                } else {
                    "—".into()
                }
            } else {
                span_seconds(summary.focus_total)
            },
        ),
        (
            "Screen time".to_string(),
            span_minutes(summary.screen_minutes),
        ),
        ("Commits".to_string(), thousands(summary.commits as u64)),
        ("Packages".to_string(), thousands(summary.installs as u64)),
        ("New plugins".to_string(), summary.plugins.len().to_string()),
    ];

    card(
        &colors,
        &format!("YOUR OMARCHY · {}", period.short().to_uppercase()),
        &period.short(),
        &period.label(),
        &format!("{}, here is your {}.", slides::user_name(), period.noun()),
        &rows,
        &badge,
    )
}

struct Colors {
    background: String,
    accent: String,
    foreground: String,
    muted: String,
    surface: String,
}

impl Colors {
    fn new(palette: &Palette) -> Self {
        Self {
            background: hex(palette.hex("background")),
            accent: hex(palette.hex("accent")),
            foreground: hex(palette.hex("foreground")),
            muted: hex(palette.hex("dark_foreground")),
            surface: hex(palette.hex("lighter_background")),
        }
    }
}

fn card(
    colors: &Colors,
    kicker: &str,
    big: &str,
    subtitle: &str,
    greeting: &str,
    rows: &[(String, String)],
    footer: &str,
) -> String {
    let background = &colors.background;
    let accent = &colors.accent;
    let foreground = &colors.foreground;
    let muted = &colors.muted;
    let surface = &colors.surface;

    let mut body = format!(
        r#"<rect width="{W}" height="{H}" fill="{background}"/>
<rect x="0" y="0" width="10" height="{H}" fill="{accent}"/>
<rect x="88" y="96" width="14" height="14" rx="7" fill="{accent}"/>
<text x="120" y="110" font-family="JetBrainsMono Nerd Font, monospace" font-size="24" letter-spacing="6" fill="{accent}">{kicker}</text>
<text x="88" y="360" font-family="iA Writer Quattro S, sans-serif" font-size="190" font-weight="700" fill="{accent}">{big}</text>
<text x="88" y="440" font-family="iA Writer Quattro S, sans-serif" font-size="56" font-weight="700" fill="{foreground}">{subtitle}</text>
<text x="88" y="500" font-family="iA Writer Quattro S, sans-serif" font-size="32" fill="{muted}">{greeting}</text>
<line x1="88" y1="580" x2="992" y2="580" stroke="{surface}" stroke-width="2"/>
"#,
        kicker = escape(kicker),
        big = escape(big),
        subtitle = escape(subtitle),
        greeting = escape(greeting),
    );

    let mut y = 660;
    for (label, value) in rows.iter().take(5) {
        body.push_str(&format!(
            r#"<text x="88" y="{y}" font-family="iA Writer Quattro S, sans-serif" font-size="30" fill="{muted}">{label}</text>
<text x="992" y="{y}" text-anchor="end" font-family="JetBrainsMono Nerd Font, monospace" font-size="34" fill="{foreground}">{value}</text>
<line x1="88" y1="{line}" x2="992" y2="{line}" stroke="{surface}" stroke-width="1"/>
"#,
            label = escape(label),
            value = escape(value),
            line = y + 36,
        ));
        y += 100;
    }

    body.push_str(&format!(
        r#"<text x="88" y="1292" font-family="JetBrainsMono Nerd Font, monospace" font-size="22" fill="{muted}">{footer}</text>
<text x="992" y="1292" text-anchor="end" font-family="JetBrainsMono Nerd Font, monospace" font-size="22" fill="{muted}">your-omarchy</text>
</svg>"#,
        footer = escape(footer),
    ));

    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">{body}"#
    )
}

fn hex(value: u32) -> String {
    format!("#{value:06x}")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn host(hostname: &str) -> String {
    if hostname.is_empty() {
        "this machine".into()
    } else {
        hostname.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_markup_in_user_strings() {
        assert_eq!(escape("a<b>&\"c\""), "a&lt;b&gt;&amp;&quot;c&quot;");
    }

    #[test]
    fn formats_colors_as_css_hex() {
        assert_eq!(hex(0x7d82d9), "#7d82d9");
        assert_eq!(hex(0x000001), "#000001");
    }
}

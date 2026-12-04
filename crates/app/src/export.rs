//! Share cards, drawn as SVG and rasterised with `rsvg-convert` when available.
//! Four shapes for the same story: a 9:16 story, a square feed post, the
//! standard 1080×1350 banner, and a terminal card made of box borders and ANSI
//! colours. The deck's finale slide uses the same bundle for copy/save.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use chrono::{Datelike, Local};
use your_omarchy_core::text::{span_minutes, span_seconds, thousands};
use your_omarchy_core::{PeriodSummary, Wrapped};

use crate::theme::Palette;

const W: u32 = 1080;
const H: u32 = 1350;
/// Visible width between the box borders on the terminal card.
const ASCII_WIDTH: usize = 62;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// 9:16, 1080×1920 — stories and mobile.
    Story,
    /// 1:1, 1080×1080 — feed posts.
    Square,
    /// 4:5, 1080×1350 — the standard banner.
    Banner,
    /// Plain text with box borders and ANSI colours.
    Terminal,
}

impl Format {
    pub const ALL: [Format; 4] = [
        Format::Story,
        Format::Square,
        Format::Banner,
        Format::Terminal,
    ];

    pub fn from_arg(value: &str) -> Option<Self> {
        match value.to_lowercase().as_str() {
            "story" | "9:16" | "vertical" => Some(Format::Story),
            "square" | "1:1" | "feed" => Some(Format::Square),
            "banner" | "standard" | "4:5" | "card" => Some(Format::Banner),
            "terminal" | "ansi" | "ascii" | "text" => Some(Format::Terminal),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Format::Story => "Story 9:16",
            Format::Square => "Square 1:1",
            Format::Banner => "Banner 4:5",
            Format::Terminal => "Terminal",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Format::Story => "story",
            Format::Square => "square",
            Format::Banner => "banner",
            Format::Terminal => "terminal",
        }
    }

    pub fn dimensions(self) -> Option<(u32, u32)> {
        match self {
            Format::Story => Some((1080, 1920)),
            Format::Square => Some((1080, 1080)),
            Format::Banner => Some((W, H)),
            Format::Terminal => None,
        }
    }
}

/// Everything the final slide needs to copy or save a card, pre-rendered once
/// when the deck is built so button presses stay instant.
#[derive(Debug, Clone)]
pub struct ShareBundle {
    label: String,
    cards: Vec<(Format, String)>,
}

impl ShareBundle {
    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn card(&self, format: Format) -> Option<&str> {
        self.cards
            .iter()
            .find(|(candidate, _)| *candidate == format)
            .map(|(_, content)| content.as_str())
    }

    fn from_parts(label: String, render: impl Fn(Format) -> String) -> Self {
        Self {
            label,
            cards: Format::ALL
                .iter()
                .map(|format| (*format, render(*format)))
                .collect(),
        }
    }
}

pub fn bundle_year(wrapped: &Wrapped, palette: &Palette, who: &str) -> ShareBundle {
    let year = Local::now().year();
    ShareBundle::from_parts(year.to_string(), |format| {
        render_year(wrapped, palette, format, who)
    })
}

pub fn bundle_period(summary: &PeriodSummary, palette: &Palette, who: &str) -> ShareBundle {
    ShareBundle::from_parts(summary.period.short(), |format| {
        render_period(summary, palette, format, who)
    })
}

pub fn write_format(
    wrapped: &Wrapped,
    palette: &Palette,
    out: &Path,
    format: Format,
    who: &str,
) -> Result<PathBuf, String> {
    finish(format, render_year(wrapped, palette, format, who), out)
}

pub fn write_period_format(
    summary: &PeriodSummary,
    palette: &Palette,
    out: &Path,
    format: Format,
    who: &str,
) -> Result<PathBuf, String> {
    finish(format, render_period(summary, palette, format, who), out)
}

/// `--format all` writes every shape next to the requested path.
pub fn write_all(
    wrapped: &Wrapped,
    palette: &Palette,
    out: &Path,
    who: &str,
) -> Result<Vec<PathBuf>, String> {
    Format::ALL
        .iter()
        .map(|format| write_format(wrapped, palette, &suffixed(out, *format), *format, who))
        .collect()
}

pub fn write_period_all(
    summary: &PeriodSummary,
    palette: &Palette,
    out: &Path,
    who: &str,
) -> Result<Vec<PathBuf>, String> {
    Format::ALL
        .iter()
        .map(|format| write_period_format(summary, palette, &suffixed(out, *format), *format, who))
        .collect()
}

fn suffixed(out: &Path, format: Format) -> PathBuf {
    let stem = out
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "your-omarchy".into());
    out.with_file_name(format!("{stem}-{}", format.slug()))
}

fn finish(format: Format, content: String, out: &Path) -> Result<PathBuf, String> {
    if format == Format::Terminal {
        let path = out.with_extension("ansi");
        std::fs::write(&path, content).map_err(|error| error.to_string())?;
        return Ok(path);
    }
    let (width, height) = format.dimensions().unwrap_or((W, H));
    finalize(content, out, width, height)
}

fn finalize(svg: String, out: &Path, width: u32, height: u32) -> Result<PathBuf, String> {
    let svg_path = out.with_extension("svg");
    std::fs::write(&svg_path, svg).map_err(|error| error.to_string())?;

    let png_path = out.with_extension("png");
    let converted = Command::new("rsvg-convert")
        .args([
            "-w",
            &width.to_string(),
            "-h",
            &height.to_string(),
            "-o",
            png_path.to_str().unwrap_or(""),
            svg_path.to_str().unwrap_or(""),
        ])
        .status()
        .map(|status| status.success())
        .unwrap_or(false);

    Ok(if converted { png_path } else { svg_path })
}

/// Save the selected shape into `~/Pictures/your-omarchy`.
pub fn save(bundle: &ShareBundle, format: Format) -> Result<PathBuf, String> {
    let dir = export_dir();
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let stem = format!(
        "your-omarchy-{}-{}",
        sanitize(bundle.label()),
        format.slug()
    );
    let out = dir.join(stem);
    let content = bundle
        .card(format)
        .ok_or_else(|| format!("{} card is not rendered", format.label()))?;
    finish(format, content.to_string(), &out)
}

/// Save all four shapes, for the `Save all` button.
pub fn save_all(bundle: &ShareBundle) -> Result<(PathBuf, usize), String> {
    let mut saved = 0;
    for format in Format::ALL {
        save(bundle, format)?;
        saved += 1;
    }
    Ok((export_dir(), saved))
}

fn export_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    home.join("Pictures").join("your-omarchy")
}

/// Whether `wl-copy` is available, so the deck can advertise the fallback
/// before the user clicks Copy.
pub fn clipboard_ready() -> bool {
    which("wl-copy")
}

/// Copy through `wl-copy`. Raster shapes go as PNG when `rsvg-convert` can make
/// one; otherwise the SVG markup itself lands on the clipboard. When `wl-copy`
/// is missing the card is written to `~/Pictures` instead and the user gets a
/// desktop notification.
pub fn copy(bundle: &ShareBundle, format: Format) -> Result<String, String> {
    let content = bundle
        .card(format)
        .ok_or_else(|| format!("{} card is not rendered", format.label()))?;

    if format == Format::Terminal {
        if copy_text(content).is_ok() {
            return Ok(format!("Copied {} text to the clipboard.", format.label()));
        }
        let path = save_fallback(content, "txt")?;
        return Ok(saved_message(&path));
    }

    let (width, height) = format.dimensions().unwrap_or((W, H));
    let svg_path = std::env::temp_dir().join(format!(
        "your-omarchy-{}-{}.svg",
        std::process::id(),
        format.slug()
    ));
    std::fs::write(&svg_path, content).map_err(|error| error.to_string())?;

    let png_path = svg_path.with_extension("png");
    let rasterized = Command::new("rsvg-convert")
        .args([
            "-w",
            &width.to_string(),
            "-h",
            &height.to_string(),
            "-o",
            png_path.to_str().unwrap_or(""),
            svg_path.to_str().unwrap_or(""),
        ])
        .status()
        .map(|status| status.success())
        .unwrap_or(false);

    let result = if rasterized && copy_png(&png_path) {
        Ok(format!(
            "Copied {} as PNG to the clipboard.",
            format.label()
        ))
    } else if !rasterized && copy_text(content).is_ok() {
        Ok(format!(
            "Copied {} SVG markup to the clipboard (PNG needs rsvg-convert).",
            format.label()
        ))
    } else if rasterized {
        // `wl-copy` refused the PNG: keep the raster the user asked for.
        match std::fs::read(&png_path) {
            Ok(bytes) => save_fallback_bytes(&bytes, "png").map(|path| saved_message(&path)),
            Err(_) => save_fallback(content, "svg").map(|path| saved_message(&path)),
        }
    } else {
        save_fallback(content, "svg").map(|path| saved_message(&path))
    };

    let _ = std::fs::remove_file(&svg_path);
    let _ = std::fs::remove_file(&png_path);
    result
}

fn saved_message(path: &Path) -> String {
    format!("Saved to {} (wl-copy missing)", short_path(path))
}

/// `~/Pictures/your-omarchy-2026.png` reads better than a temp path.
fn short_path(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    format!("~/Pictures/{name}")
}

fn save_fallback(content: &str, extension: &str) -> Result<PathBuf, String> {
    save_fallback_bytes(content.as_bytes(), extension)
}

fn save_fallback_bytes(content: &[u8], extension: &str) -> Result<PathBuf, String> {
    let path = pictures_file(extension)?;
    std::fs::write(&path, content).map_err(|error| error.to_string())?;
    notify(&format!(
        "Card saved to {} (wl-copy not installed)",
        short_path(&path)
    ));
    Ok(path)
}

fn pictures_file(extension: &str) -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = home.join("Pictures");
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let year = Local::now().year();
    Ok(dir.join(pictures_name(year, extension)))
}

fn pictures_name(year: i32, extension: &str) -> String {
    format!("your-omarchy-{year}.{extension}")
}

fn notify(message: &str) {
    let _ = Command::new("notify-send")
        .args(["Your Omarchy", message])
        .status();
}

fn which(tool: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(tool).is_file()))
        .unwrap_or(false)
}

fn copy_text(content: &str) -> Result<(), String> {
    let mut child = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|error| format!("wl-copy is not available: {error}"))?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin
            .write_all(content.as_bytes())
            .map_err(|error| format!("could not write to wl-copy: {error}"))?;
    }
    let status = child
        .wait()
        .map_err(|error| format!("wl-copy failed: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("wl-copy exited with an error".into())
    }
}

fn copy_png(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    Command::new("wl-copy")
        .args(["--type", "image/png"])
        .stdin(Stdio::from(file))
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn sanitize(label: &str) -> String {
    label
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' {
                ch
            } else {
                '-'
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Content

struct Card {
    kicker: String,
    big: String,
    subtitle: String,
    greeting: String,
    rows: Vec<(String, String)>,
    footer: String,
    quote: String,
}

fn year_card(wrapped: &Wrapped, who: &str) -> Card {
    let year = Local::now().year();
    let profile = wrapped.archetype();
    let days = wrapped.days_since_install().unwrap_or_default();

    let mut rows = vec![
        ("Archetype".to_string(), profile.title().to_string()),
        ("Days on Omarchy".to_string(), days.to_string()),
        (
            "Packages installed".to_string(),
            thousands(wrapped.pacman.installs as u64),
        ),
    ];
    if wrapped.git.commits > 0 {
        rows.push((
            "Commits written".to_string(),
            thousands(wrapped.git.commits as u64),
        ));
    }
    if wrapped.screen.total_minutes > 0 {
        rows.push((
            "Screen time tracked".to_string(),
            span_minutes(wrapped.screen.total_minutes),
        ));
    }
    if rows.len() < 5 {
        rows.push((
            "Plugins authored".to_string(),
            wrapped.plugins.authored.len().to_string(),
        ));
    }

    Card {
        kicker: format!("YOUR OMARCHY {year}"),
        big: year.to_string(),
        subtitle: format!("{days} days of Omarchy. The receipts."),
        greeting: format!("{}, {} at heart.", who, profile.title()),
        rows,
        footer: host(&wrapped.hostname),
        quote: profile.signature,
    }
}

fn period_card(summary: &PeriodSummary, who: &str) -> Card {
    let period = summary.period;
    let profile = summary.archetype();
    let badge = format!(
        "{} of {} days measured",
        summary.measured_days,
        summary.days.len()
    );

    let rows = vec![
        ("Archetype".to_string(), profile.title().to_string()),
        ("Focused time".to_string(), focus_label(summary.focus_total)),
        (
            "Screen time".to_string(),
            span_minutes(summary.screen_minutes),
        ),
        ("Commits".to_string(), thousands(summary.commits as u64)),
        ("Packages".to_string(), thousands(summary.installs as u64)),
    ];

    Card {
        kicker: format!("YOUR OMARCHY · {}", period.short().to_uppercase()),
        big: period.short(),
        subtitle: period.label(),
        greeting: format!("{}, here is your {}.", who, period.noun()),
        rows,
        footer: badge,
        quote: profile.signature,
    }
}

fn focus_label(seconds: u64) -> String {
    if seconds == 0 {
        "—".into()
    } else if seconds < 60 {
        "<1m".into()
    } else {
        span_seconds(seconds)
    }
}

fn render_year(wrapped: &Wrapped, palette: &Palette, format: Format, who: &str) -> String {
    let card = year_card(wrapped, who);
    render(palette, format, &card)
}

fn render_period(summary: &PeriodSummary, palette: &Palette, format: Format, who: &str) -> String {
    let card = period_card(summary, who);
    render(palette, format, &card)
}

fn render(palette: &Palette, format: Format, card: &Card) -> String {
    let colors = Colors::new(palette);
    match format {
        Format::Terminal => render_ascii(&colors, card),
        other => render_svg(&colors, other.dimensions().unwrap_or((W, H)), card),
    }
}

// ---------------------------------------------------------------------------
// SVG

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

fn render_svg(colors: &Colors, (width, height): (u32, u32), card: &Card) -> String {
    let background = &colors.background;
    let accent = &colors.accent;
    let foreground = &colors.foreground;
    let muted = &colors.muted;
    let surface = &colors.surface;

    let w = width as f32;
    let h = height as f32;
    let left = 88.0;
    let right = w - 88.0;
    let top = h * 0.071;
    let big_size = (h * 0.141).clamp(120.0, 240.0);
    let big_y = h * 0.267;
    let subtitle_size = (h * 0.030).clamp(34.0, 44.0);
    let subtitle_y = h * 0.326;
    let greeting_size = (h * 0.024).clamp(24.0, 34.0);
    let greeting_y = h * 0.370;
    let rule_y = h * 0.430;
    let rows_y = h * 0.489;
    let row_step = h * 0.074;
    let footer_y = h - 58.0;

    let mut body = format!(
        r#"<rect width="{width}" height="{height}" fill="{background}"/>
<rect x="0" y="0" width="10" height="{height}" fill="{accent}"/>
<rect x="{left}" y="{dot}" width="14" height="14" rx="7" fill="{accent}"/>
<text x="{kicker_x}" y="{kicker_y}" font-family="JetBrainsMono Nerd Font, monospace" font-size="24" letter-spacing="6" fill="{accent}">{kicker}</text>
<text x="{left}" y="{big_y}" font-family="iA Writer Quattro S, sans-serif" font-size="{big_size}" font-weight="700" fill="{accent}">{big}</text>
<text x="{left}" y="{subtitle_y}" font-family="iA Writer Quattro S, sans-serif" font-size="{subtitle_size}" font-weight="700" fill="{foreground}">{subtitle}</text>
<text x="{left}" y="{greeting_y}" font-family="iA Writer Quattro S, sans-serif" font-size="{greeting_size}" fill="{muted}">{greeting}</text>
<line x1="{left}" y1="{rule_y}" x2="{right}" y2="{rule_y}" stroke="{surface}" stroke-width="2"/>
"#,
        width = width,
        height = height,
        left = left,
        dot = top,
        kicker_x = left + 32.0,
        kicker_y = top + 14.0,
        big_y = big_y,
        big_size = big_size,
        subtitle_y = subtitle_y,
        subtitle_size = subtitle_size,
        greeting_y = greeting_y,
        greeting_size = greeting_size,
        rule_y = rule_y,
        right = right,
        kicker = escape(&card.kicker),
        big = escape(&card.big),
        subtitle = escape(&card.subtitle),
        greeting = escape(&card.greeting),
    );

    let row_size = (h * 0.0225).clamp(24.0, 34.0);
    let value_size = row_size + 2.0;
    let mut y = rows_y;
    for (label, value) in card.rows.iter().take(5) {
        body.push_str(&format!(
            r#"<text x="{left}" y="{y}" font-family="iA Writer Quattro S, sans-serif" font-size="{row_size}" fill="{muted}">{label}</text>
<text x="{right}" y="{y}" text-anchor="end" font-family="JetBrainsMono Nerd Font, monospace" font-size="{value_size}" fill="{foreground}">{value}</text>
<line x1="{left}" y1="{line}" x2="{right}" y2="{line}" stroke="{surface}" stroke-width="1"/>
"#,
            left = left,
            right = right,
            y = y,
            line = y + row_step * 0.36,
            row_size = row_size,
            value_size = value_size,
            label = escape(label),
            value = escape(value),
            muted = muted,
            foreground = foreground,
            surface = surface,
        ));
        y += row_step;
    }

    // Stories and banners have room for the signature quote; the square does not.
    if height >= 1300 {
        let quote_y = (y + h * 0.052).min(footer_y - 70.0);
        for (index, line) in wrap_text(&card.quote, 58).iter().take(2).enumerate() {
            body.push_str(&format!(
                r#"<text x="{left}" y="{y}" font-family="iA Writer Quattro S, sans-serif" font-size="26" font-style="italic" fill="{accent}">{line}</text>
"#,
                left = left,
                y = quote_y + index as f32 * 32.0,
                accent = accent,
                line = escape(line),
            ));
        }
    }

    body.push_str(&format!(
        r#"<text x="{left}" y="{footer_y}" font-family="JetBrainsMono Nerd Font, monospace" font-size="22" fill="{muted}">{footer}</text>
<text x="{right}" y="{footer_y}" text-anchor="end" font-family="JetBrainsMono Nerd Font, monospace" font-size="22" fill="{muted}">your-omarchy</text>
</svg>"#,
        left = left,
        right = right,
        footer_y = footer_y,
        footer = escape(&card.footer),
        muted = muted,
    ));

    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">{body}"#
    )
}

// ---------------------------------------------------------------------------
// Terminal card

fn render_ascii(colors: &Colors, card: &Card) -> String {
    let accent = |text: &str| ansi(&colors.accent, text);
    let muted = |text: &str| ansi(&colors.muted, text);
    let foreground = |text: &str| ansi(&colors.foreground, text);
    let surface = |text: &str| ansi(&colors.surface, text);

    let mut out = String::new();
    out.push_str(&format!("╭{}╮\n", "─".repeat(ASCII_WIDTH + 2)));
    boxed(&mut out, "", "");
    boxed(&mut out, &card.kicker, &accent(&card.kicker));
    boxed(&mut out, "", "");
    boxed(&mut out, &card.big, &accent(&card.big));
    boxed(&mut out, &card.subtitle, &foreground(&card.subtitle));
    boxed(&mut out, &card.greeting, &muted(&card.greeting));
    boxed(&mut out, "", "");
    boxed(
        &mut out,
        &"─".repeat(ASCII_WIDTH),
        &surface(&"─".repeat(ASCII_WIDTH)),
    );

    for (label, value) in card.rows.iter().take(5) {
        let gap = ASCII_WIDTH.saturating_sub(label.chars().count() + value.chars().count());
        let plain = format!("{label}{}{value}", " ".repeat(gap));
        let styled = format!("{}{}{}", muted(label), " ".repeat(gap), foreground(value));
        boxed(&mut out, &plain, &styled);
    }

    boxed(&mut out, "", "");
    for line in wrap_text(&card.quote, ASCII_WIDTH).iter().take(2) {
        boxed(&mut out, line, &accent(line));
    }

    boxed(&mut out, "", "");
    let gap = ASCII_WIDTH.saturating_sub(card.footer.chars().count() + "your-omarchy".len());
    let plain = format!("{}{}{}", card.footer, " ".repeat(gap), "your-omarchy");
    let styled = format!(
        "{}{}{}",
        muted(&card.footer),
        " ".repeat(gap),
        muted("your-omarchy")
    );
    boxed(&mut out, &plain, &styled);
    out.push_str(&format!("╰{}╯\n", "─".repeat(ASCII_WIDTH + 2)));
    out
}

fn boxed(out: &mut String, plain: &str, styled: &str) {
    let padding = ASCII_WIDTH.saturating_sub(plain.chars().count());
    out.push_str(&format!("│ {styled}{} │\n", " ".repeat(padding)));
}

fn ansi(hex: &str, text: &str) -> String {
    let value = hex.trim_start_matches('#');
    let channel = |start: usize| {
        value
            .get(start..start + 2)
            .and_then(|part| u8::from_str_radix(part, 16).ok())
            .unwrap_or(255)
    };
    format!(
        "\x1b[38;2;{};{};{}m{text}\x1b[0m",
        channel(0),
        channel(2),
        channel(4)
    )
}

fn wrap_text(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

// ---------------------------------------------------------------------------
// Helpers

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

    fn palette() -> Palette {
        Palette::parse("accent = \"#7d82d9\"\nbackground = \"#060B1E\"\n")
    }

    #[test]
    fn escapes_markup_in_user_strings() {
        assert_eq!(escape("a<b>&\"c\""), "a&lt;b&gt;&amp;&quot;c&quot;");
    }

    #[test]
    fn formats_colors_as_css_hex() {
        assert_eq!(hex(0x7d82d9), "#7d82d9");
        assert_eq!(hex(0x000001), "#000001");
    }

    #[test]
    fn parses_format_arguments() {
        assert_eq!(Format::from_arg("story"), Some(Format::Story));
        assert_eq!(Format::from_arg("1:1"), Some(Format::Square));
        assert_eq!(Format::from_arg("ANSI"), Some(Format::Terminal));
        assert_eq!(Format::from_arg("nope"), None);
    }

    #[test]
    fn every_raster_format_has_its_own_canvas() {
        assert_eq!(Format::Story.dimensions(), Some((1080, 1920)));
        assert_eq!(Format::Square.dimensions(), Some((1080, 1080)));
        assert_eq!(Format::Banner.dimensions(), Some((1080, 1350)));
        assert_eq!(Format::Terminal.dimensions(), None);
    }

    #[test]
    fn square_cards_use_a_square_viewbox() {
        let svg = render_year(&Wrapped::default(), &palette(), Format::Square, "Demo");
        assert!(svg.contains(r#"width="1080" height="1080""#));
        assert!(svg.contains("viewBox=\"0 0 1080 1080\""));
    }

    #[test]
    fn story_cards_are_taller_than_banners() {
        let story = render_year(&Wrapped::default(), &palette(), Format::Story, "Demo");
        assert!(story.contains(r#"height="1920""#));
        let banner = render_year(&Wrapped::default(), &palette(), Format::Banner, "Demo");
        assert!(banner.contains(r#"height="1350""#));
    }

    #[test]
    fn terminal_card_has_box_borders_and_colour() {
        let card = render_year(&Wrapped::default(), &palette(), Format::Terminal, "Demo");
        assert!(card.starts_with('╭'));
        assert!(card.contains("╰"));
        assert!(card.contains("YOUR OMARCHY"));
        assert!(card.contains("\x1b[38;2;"));
    }

    #[test]
    fn bundles_hold_all_four_formats() {
        let bundle = bundle_year(&Wrapped::default(), &palette(), "Demo");
        assert_eq!(bundle.cards.len(), 4);
        for format in Format::ALL {
            assert!(bundle.card(format).is_some());
        }
    }

    #[test]
    fn wraps_long_quotes_at_the_card_width() {
        let lines = wrap_text("one two three four five", 9);
        assert_eq!(lines, vec!["one two", "three", "four five"]);
    }

    #[test]
    fn file_names_drop_spaces_and_punctuation() {
        assert_eq!(sanitize("W47 · Nov"), "W47---Nov");
        assert_eq!(sanitize("2026"), "2026");
    }

    #[test]
    fn clipboard_fallbacks_read_from_pictures() {
        assert_eq!(
            short_path(Path::new("/home/u/Pictures/your-omarchy-2026.png")),
            "~/Pictures/your-omarchy-2026.png"
        );
        assert_eq!(pictures_name(2026, "png"), "your-omarchy-2026.png");
    }
}

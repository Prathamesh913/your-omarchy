//! A terminal deck for SSH, headless machines and purely textual sessions.
//!
//! It draws the same slides with 24-bit ANSI colour and reads single keystrokes
//! in raw mode, so `your-omarchy tui` works without a compositor.

use std::io::{self, IsTerminal, Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use your_omarchy_core::text::{span_seconds, thousands};

use crate::slides::Slide;
use crate::theme::Palette;

const AUTOPLAY_SECONDS: f32 = 6.0;

pub fn run(slides: &[Slide], palette: &Palette, start: usize) -> Result<(), String> {
    if slides.is_empty() {
        return Ok(());
    }
    let start = start.min(slides.len() - 1);
    let (_, columns) = terminal_size();
    let ansi = io::stdout().is_terminal();

    let guard = TerminalGuard::enter();
    if !ansi || !guard.raw {
        for (index, slide) in slides.iter().enumerate().skip(start) {
            let rendered = render_frame(
                &frame(slide),
                index,
                slides.len(),
                0.0,
                palette,
                false,
                columns,
            );
            if writeln!(io::stdout(), "{rendered}").is_err() {
                break;
            }
        }
        return Ok(());
    }

    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || read_keys(sender));

    let mut index = start;
    let mut playing = true;
    let mut paused = false;
    let mut progress = 0.0f32;
    let mut last = Instant::now();
    let mut out = io::stdout();

    loop {
        let (_, columns) = terminal_size();
        let text = render_frame(
            &frame(&slides[index]),
            index,
            slides.len(),
            progress,
            palette,
            true,
            columns,
        );
        let _ = write!(out, "{text}");
        let _ = out.flush();

        let wait = if playing && !paused {
            let remaining = AUTOPLAY_SECONDS - progress * AUTOPLAY_SECONDS;
            Duration::from_secs_f32(remaining.max(0.05))
        } else {
            Duration::from_secs(3600)
        };

        let event = receiver.recv_timeout(wait);
        let now = Instant::now();
        if playing && !paused {
            progress += now.duration_since(last).as_secs_f32() / AUTOPLAY_SECONDS;
        }
        last = now;

        if progress >= 1.0 {
            progress = 0.0;
            if index + 1 < slides.len() {
                index += 1;
            } else {
                playing = false;
            }
        }

        match event {
            Ok(Key::Next) => {
                progress = 0.0;
                if index + 1 < slides.len() {
                    index += 1;
                }
            }
            Ok(Key::Prev) => {
                progress = 0.0;
                index = index.saturating_sub(1);
            }
            Ok(Key::Toggle) => {
                playing = !playing;
                if playing && index + 1 == slides.len() {
                    index = 0;
                    progress = 0.0;
                }
            }
            Ok(Key::Space) => {
                if playing {
                    paused = !paused;
                } else {
                    progress = 0.0;
                    if index + 1 < slides.len() {
                        index += 1;
                    }
                }
            }
            Ok(Key::Quit) => break,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    drop(guard);
    Ok(())
}

enum Key {
    Next,
    Prev,
    Toggle,
    Space,
    Quit,
}

fn read_keys(sender: mpsc::Sender<Key>) {
    let mut stdin = io::stdin();
    loop {
        let mut byte = [0u8; 1];
        if stdin.read_exact(&mut byte).is_err() {
            break;
        }
        let key = match byte[0] {
            3 | b'q' | b'Q' => Some(Key::Quit),
            b'\r' | b'\n' | b'l' | b'L' | b'n' | b'N' | b'j' | b'J' => Some(Key::Next),
            b'h' | b'H' | b'k' | b'K' => Some(Key::Prev),
            b'p' | b'P' => Some(Key::Toggle),
            b' ' => Some(Key::Space),
            27 => {
                let mut sequence = [0u8; 2];
                if stdin.read_exact(&mut sequence).is_err() {
                    Some(Key::Quit)
                } else {
                    match &sequence {
                        b"[C" | b"[B" => Some(Key::Next),
                        b"[D" | b"[A" => Some(Key::Prev),
                        _ => None,
                    }
                }
            }
            _ => None,
        };
        if let Some(key) = key {
            if sender.send(key).is_err() {
                break;
            }
        }
    }
}

struct TerminalGuard {
    raw: bool,
}

impl TerminalGuard {
    fn enter() -> Self {
        let raw = Command::new("stty")
            .args(["raw", "-echo"])
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false);
        if raw {
            print!("\x1b[?25l\x1b[2J\x1b[H");
            let _ = io::stdout().flush();
        }
        Self { raw }
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        if self.raw {
            let _ = Command::new("stty")
                .arg("sane")
                .stderr(Stdio::null())
                .status();
            let _ = write!(io::stdout(), "\x1b[2J\x1b[H\x1b[?25h");
            let _ = io::stdout().flush();
        } else {
            let _ = writeln!(io::stdout());
        }
    }
}

fn terminal_size() -> (usize, usize) {
    Command::new("stty")
        .arg("size")
        .stderr(Stdio::null())
        .output()
        .ok()
        .and_then(|output| {
            let text = String::from_utf8_lossy(&output.stdout).to_string();
            let mut parts = text.split_whitespace();
            let rows = parts.next()?.parse::<usize>().ok()?;
            let columns = parts.next()?.parse::<usize>().ok()?;
            Some((rows, columns))
        })
        .unwrap_or((24, 80))
}

struct Frame {
    kicker: String,
    big: Vec<String>,
    caption: String,
    rows: Vec<(String, String)>,
}

fn frame(slide: &Slide) -> Frame {
    let kicker = slide.kicker().to_string();
    match slide {
        Slide::Cover {
            hostname,
            days,
            year,
        } => Frame {
            kicker,
            big: vec![year.to_string()],
            caption: format!("{hostname} · {days} days of Omarchy. Time for the receipts."),
            rows: Vec::new(),
        },
        Slide::DayZero { date, time, days } => Frame {
            kicker,
            big: vec![date.clone()],
            caption: format!("{days} days ago, at {time}. No going back."),
            rows: Vec::new(),
        },
        Slide::FirstLight { date, time } => Frame {
            kicker,
            big: vec![date.clone()],
            caption: format!("{time} — Omarchy's installer drew its first breath."),
            rows: Vec::new(),
        },
        Slide::FirstApp { name, date } => Frame {
            kicker,
            big: vec![name.clone()],
            caption: format!("{date} — the first package that was your idea."),
            rows: Vec::new(),
        },
        Slide::Packages {
            installs,
            upgrades,
            aur,
            apps,
        } => Frame {
            kicker,
            big: vec![format!("{} packages later", thousands(*installs))],
            caption: format!("{apps} apps found in the launcher."),
            rows: vec![
                ("Installed".into(), thousands(*installs)),
                ("Upgraded".into(), thousands(*upgrades)),
                ("From the AUR".into(), thousands(*aur)),
            ],
        },
        Slide::InstallDay {
            date,
            count,
            second,
            second_count,
            aur,
            caption,
        } => Frame {
            kicker,
            big: vec![format!("{} packages", thousands(*count))],
            caption: if caption.is_empty() {
                format!("{date}. Nothing since has come close.")
            } else {
                caption.clone()
            },
            rows: vec![
                (format!("Runner-up · {second}"), thousands(*second_count)),
                ("Still running from the AUR".into(), thousands(*aur)),
            ],
        },
        Slide::Shipped {
            commits,
            repos,
            projects,
            top,
            languages,
            last,
        } => {
            let mut rows: Vec<(String, String)> = top
                .iter()
                .map(|(name, count, checkouts)| {
                    let detail = if *checkouts > 1 {
                        format!("{count} commits · {checkouts} checkouts")
                    } else {
                        format!("{count} commits")
                    };
                    (name.clone(), detail)
                })
                .collect();
            rows.push(("Projects".into(), projects.to_string()));
            rows.push(("Checkouts".into(), repos.to_string()));
            rows.push((
                "Languages".into(),
                languages
                    .iter()
                    .map(|(extension, count)| format!(".{extension} {count}"))
                    .collect::<Vec<_>>()
                    .join("  "),
            ));
            Frame {
                kicker,
                big: vec![format!("{} commits", thousands(*commits))],
                caption: format!(
                    "across {projects} projects ({repos} checkouts). Your last one landed {last}."
                ),
                rows,
            }
        }
        Slide::Binds {
            total,
            modifiers,
            actions,
        } => {
            let mut rows: Vec<(String, String)> = modifiers
                .iter()
                .map(|(name, count)| (format!("modifier {name}"), format!("{count} of {total}")))
                .collect();
            rows.extend(
                actions
                    .iter()
                    .map(|(name, count)| (name.clone(), format!("{count}×"))),
            );
            Frame {
                kicker,
                big: vec![format!("{} binds", thousands(*total))],
                caption: "On top of every default Omarchy ships with.".into(),
                rows,
            }
        }
        Slide::Toolkit {
            scripts,
            nvim,
            units,
            fonts,
        } => Frame {
            kicker,
            big: vec!["Your own tools".into()],
            caption: "The toolkit you built around the desktop.".into(),
            rows: vec![
                ("Scripts in ~/.local/bin".into(), scripts.to_string()),
                ("Neovim plugins".into(), nvim.to_string()),
                ("User services".into(), units.to_string()),
                ("Fonts installed".into(), fonts.to_string()),
            ],
        },
        Slide::Clipboard {
            items,
            images,
            recent_items,
            copies,
        } => Frame {
            kicker,
            big: vec![thousands(if *copies > 0 { *copies } else { *items })],
            caption: if *copies > 0 {
                format!(
                    "copied since tracking began. {images} of the retained 500 were screenshots."
                )
            } else {
                format!(
                    "kept — Omarchy only keeps the latest 500, so this is a window, not a total. {images} of them were screenshots."
                )
            },
            rows: recent_items
                .iter()
                .map(|(kind, text, when)| {
                    let label = match kind.as_str() {
                        "image" => "SCREENSHOT",
                        "url" => "URL",
                        _ => "TEXT",
                    };
                    (
                        label.to_string(),
                        if kind == "image" {
                            when.clone()
                        } else {
                            text.clone()
                        },
                    )
                })
                .collect(),
        },
        Slide::FirstPlugin {
            name,
            author,
            date,
            has_more,
        } => Frame {
            kicker,
            big: vec![name.clone()],
            caption: format!(
                "{author} · {date}.{}",
                if *has_more {
                    " It would not be the last."
                } else {
                    ""
                }
            ),
            rows: Vec::new(),
        },
        Slide::Garden { rows, installed } => Frame {
            kicker,
            big: vec![format!("{} written by you", rows.len())],
            caption: format!("out of {installed} plugins on this machine."),
            rows: rows.clone(),
        },
        Slide::Heatmap {
            columns,
            total,
            span,
            busiest,
            title,
            ..
        } => Frame {
            kicker,
            big: vec![total.clone()],
            caption: format!("{title}. Awake, hour by hour."),
            rows: vec![
                ("Span".into(), span.clone()),
                ("Busiest".into(), busiest.clone()),
                ("Days shown".into(), columns.len().to_string()),
            ],
        },
        Slide::ScreenTime {
            total,
            busiest_date,
            busiest,
            peak,
            latest,
            night,
            streak,
            caption,
        } => Frame {
            kicker,
            big: vec![total.clone()],
            caption: if caption.is_empty() {
                "in front of the screen.".into()
            } else {
                caption.clone()
            },
            rows: vec![
                (format!("Busiest day · {busiest_date}"), busiest.clone()),
                ("Peak hour".into(), peak.clone()),
                ("Latest night".into(), latest.clone()),
                ("Longest streak".into(), format!("{streak} days")),
                ("After 10pm".into(), format!("{night}% of it")),
            ],
        },
        Slide::Apps { rows, caption } => Frame {
            kicker,
            big: vec!["Where the time went".into()],
            caption: caption.clone(),
            rows: rows
                .iter()
                .map(|(app, span, _)| (app.clone(), span.clone()))
                .collect(),
        },
        Slide::Terminal {
            rows,
            commands,
            caption,
        } => Frame {
            kicker,
            big: vec![format!("{} commands", thousands(*commands))],
            caption: if caption.is_empty() {
                "The ones you reached for without thinking.".into()
            } else {
                caption.clone()
            },
            rows: rows
                .iter()
                .map(|(command, count)| (format!("$ {command}"), format!("{count}×")))
                .collect(),
        },
        Slide::Agents {
            name,
            tokens,
            days,
            model,
            agents,
        } => Frame {
            kicker,
            big: vec![name.clone()],
            caption: format!("{tokens} tokens across {days} active days."),
            rows: vec![
                ("Main model".into(), model.clone()),
                ("Agents that saw use".into(), agents.clone()),
            ],
        },
        Slide::Aesthetic {
            theme,
            themes,
            edits,
        } => Frame {
            kicker,
            big: vec![theme.clone()],
            caption: "And the look you landed on.".into(),
            rows: vec![
                ("Themes tried".into(), themes.clone()),
                ("Config files edited".into(), edits.clone()),
            ],
        },
        Slide::Spine { events, span } => Frame {
            kicker,
            big: vec!["From wiped disk to here".into()],
            caption: "One line through the whole year.".into(),
            rows: events
                .iter()
                .take(8)
                .map(|event| {
                    (
                        format!("{} · {}", event.date, event.title),
                        event.detail.clone(),
                    )
                })
                .chain(std::iter::once(("Span".to_string(), span.clone())))
                .collect(),
        },
        Slide::PluginCard {
            headline,
            caption,
            rows,
            ..
        } => Frame {
            kicker,
            big: vec![headline.clone()],
            caption: caption.clone(),
            rows: rows.clone(),
        },
        Slide::PeriodCover { big, label, sub } => Frame {
            kicker,
            big: vec![big.clone()],
            caption: format!("{label}. {sub}"),
            rows: Vec::new(),
        },
        Slide::Count {
            value,
            unit,
            caption,
            icon: _,
        } => Frame {
            kicker,
            big: vec![format!("{} {}", thousands(*value), unit)],
            caption: caption.clone(),
            rows: Vec::new(),
        },
        Slide::Desks {
            headline,
            caption,
            rows,
        } => Frame {
            kicker,
            big: vec![headline.clone()],
            caption: caption.clone(),
            rows: rows
                .iter()
                .map(|(workspace, duration, app, _)| {
                    let detail = if app.is_empty() {
                        duration.clone()
                    } else {
                        format!("{duration} · mostly {app}")
                    };
                    (workspace.clone(), detail)
                })
                .collect(),
        },
        Slide::Rows {
            headline,
            caption,
            rows,
        } => Frame {
            kicker,
            big: vec![headline.clone()],
            caption: caption.clone(),
            rows: rows.clone(),
        },
        Slide::GatheringSignals {
            headline,
            caption,
            rows,
        } => Frame {
            kicker,
            big: vec![headline.clone()],
            caption: caption.clone(),
            rows: rows.clone(),
        },
        Slide::Outro {
            headline,
            sub,
            rows,
        } => Frame {
            kicker,
            big: vec![headline.clone()],
            caption: sub.clone(),
            rows: rows.clone(),
        },
        Slide::Empty {
            headline,
            body: text,
        } => Frame {
            kicker,
            big: vec![headline.clone()],
            caption: text.clone(),
            rows: vec![(
                "Start tracking".into(),
                "systemctl --user enable --now your-omarchy-track".into(),
            )],
        },
        Slide::WorkVsPlay {
            play_seconds,
            work_seconds: _,
            top_games,
        } => Frame {
            kicker,
            big: vec![format!("{} play", span_seconds(*play_seconds))],
            caption: format!(
                "{} of focused time was play. The rest was work.",
                span_seconds(*play_seconds)
            ),
            rows: top_games
                .iter()
                .map(|(game, time)| (game.clone(), time.clone()))
                .collect(),
        },

        Slide::Finale {
            rows,
            icons: _,
            year,
            hostname,
        } => Frame {
            kicker,
            big: vec!["That's a wrap.".into()],
            caption: format!("{year} on {hostname}, by the numbers."),
            rows: rows.clone(),
        },
        Slide::Archetype {
            title,
            tagline,
            criteria,
            quote,
        } => Frame {
            kicker,
            big: vec![title.clone()],
            caption: tagline.clone(),
            rows: criteria
                .iter()
                .enumerate()
                .map(|(i, c)| (format!("Signal {}", i + 1), c.clone()))
                .chain(std::iter::once(("Verdict".into(), format!("\"{quote}\""))))
                .collect(),
        },
    }
}

fn render_frame(
    frame: &Frame,
    index: usize,
    total: usize,
    progress: f32,
    palette: &Palette,
    ansi: bool,
    columns: usize,
) -> String {
    let width = columns.clamp(48, 100);
    let inner = width.saturating_sub(4);
    let accent = palette.hex("accent");
    let foreground = palette.hex("foreground");
    let muted = palette.hex("dark_foreground");
    let surface = palette.hex("lighter_background");

    let mut lines = vec![
        String::new(),
        format!(
            "  {}{}{}  {}{:02} / {:02}{}",
            fg(ansi, accent),
            bold(ansi),
            fit(&frame.kicker.to_uppercase(), inner),
            fg(ansi, muted),
            index + 1,
            total,
            reset(ansi)
        ),
        format!(
            "  {}{}{}",
            fg(ansi, surface),
            "─".repeat(inner),
            reset(ansi)
        ),
        String::new(),
    ];

    for big in &frame.big {
        lines.push(format!(
            "  {}{}{}{}",
            bold(ansi),
            fg(ansi, accent),
            fit(big, inner),
            reset(ansi)
        ));
        lines.push(String::new());
    }

    if !frame.caption.is_empty() {
        for line in wrap(&frame.caption, inner.saturating_sub(2)) {
            lines.push(format!("  {}{}{}", fg(ansi, muted), line, reset(ansi)));
        }
        lines.push(String::new());
    }

    if !frame.rows.is_empty() {
        let label_width = frame
            .rows
            .iter()
            .map(|(label, _)| label.chars().count())
            .max()
            .unwrap_or(0)
            .min(inner.saturating_sub(12))
            .max(1);
        for (label, value) in &frame.rows {
            let label = fit(label, label_width);
            let value_width = inner.saturating_sub(label_width + 3);
            let value = fit(value, value_width);
            let pad = " ".repeat(label_width.saturating_sub(label.chars().count()) + 2);
            lines.push(format!(
                "  {}{}{}{}{}{}{}",
                fg(ansi, muted),
                label,
                pad,
                reset(ansi),
                fg(ansi, foreground),
                value,
                reset(ansi)
            ));
        }
        lines.push(String::new());
    }

    lines.push(format!(
        "  {}",
        segment_line(index, total, progress, palette, ansi, inner)
    ));
    lines.push(format!(
        "  {}{}{}",
        fg(ansi, muted),
        fit(
            "h/← prev   l/→ next   space pause   p autoplay   q quit",
            inner
        ),
        reset(ansi)
    ));
    lines.push(String::new());

    lines.join("\n")
}

fn segment_line(
    index: usize,
    total: usize,
    progress: f32,
    palette: &Palette,
    ansi: bool,
    width: usize,
) -> String {
    if total == 0 {
        return String::new();
    }
    let per = ((width.saturating_sub(total.saturating_sub(1))) / total).max(1);
    let mut out = String::new();
    for segment in 0..total {
        let filled = if segment < index {
            per
        } else if segment == index {
            (per as f32 * progress.clamp(0.0, 1.0)).round() as usize
        } else {
            0
        };
        out.push_str(&fg(ansi, palette.hue_hex(segment)));
        out.push_str(&"━".repeat(filled.min(per)));
        out.push_str(&fg(ansi, palette.hex("lighter_background")));
        out.push_str(&"─".repeat(per.saturating_sub(filled)));
        out.push_str(reset(ansi));
        if segment + 1 < total {
            out.push(' ');
        }
    }
    out
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return vec![String::new()];
    }
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if line.is_empty() {
            line.push_str(word);
        } else if line.chars().count() + 1 + word.chars().count() <= width {
            line.push(' ');
            line.push_str(word);
        } else {
            lines.push(fit(&line, width));
            line = word.to_string();
        }
    }
    if !line.is_empty() {
        lines.push(fit(&line, width));
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn fit(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= width {
        return text.to_string();
    }
    if width == 1 {
        return "…".into();
    }
    let mut out: String = text.chars().take(width - 1).collect();
    out.push('…');
    out
}

fn fg(ansi: bool, hex: u32) -> String {
    if ansi {
        format!(
            "\x1b[38;2;{};{};{}m",
            (hex >> 16) & 0xff,
            (hex >> 8) & 0xff,
            hex & 0xff
        )
    } else {
        String::new()
    }
}

fn bold(ansi: bool) -> &'static str {
    if ansi {
        "\x1b[1m"
    } else {
        ""
    }
}

fn reset(ansi: bool) -> &'static str {
    if ansi {
        "\x1b[0m"
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_and_truncates_to_the_terminal() {
        assert_eq!(wrap("one two three", 7), vec!["one two", "three"]);
        assert_eq!(fit("short", 10), "short");
        assert_eq!(fit("a very long headline", 6), "a ver…");
    }

    #[test]
    fn progress_segments_fill_from_the_left() {
        let palette = Palette::parse("");
        assert_eq!(segment_line(0, 3, 0.0, &palette, false, 11), "─── ─── ───");
        assert_eq!(segment_line(1, 3, 0.0, &palette, false, 11), "━━━ ─── ───");
        assert_eq!(segment_line(1, 3, 1.0, &palette, false, 11), "━━━ ━━━ ───");
    }

    #[test]
    fn frames_carry_the_slide_content() {
        let slide = Slide::Count {
            value: 42,
            unit: "commits".into(),
            caption: "authored this week.".into(),
            icon: None,
        };
        let frame = frame(&slide);
        assert_eq!(frame.big, vec!["42 commits"]);
        assert!(frame.caption.contains("authored"));
    }

    #[test]
    fn plain_rendering_has_no_escape_codes() {
        let palette = Palette::parse("");
        let slide = Slide::Count {
            value: 42,
            unit: "commits".into(),
            caption: "authored this week.".into(),
            icon: None,
        };
        let rendered = render_frame(&frame(&slide), 0, 1, 0.5, &palette, false, 60);
        assert!(!rendered.contains('\x1b'));
        assert!(rendered.contains("commits"));
    }
}

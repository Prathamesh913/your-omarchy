//! Terminal surface for the non-graphical parts: `doctor` explains what this
//! machine can and cannot feed the recaps, `backfill` reconstructs old days.

use std::path::Path;

use chrono::Datelike;
use your_omarchy_core::period::Period;
use your_omarchy_core::store::{load_config, Store, MEASURED};
use your_omarchy_core::summary;
use your_omarchy_core::text::span_seconds;
use your_omarchy_core::{backfill, Paths, Wrapped};

pub fn doctor(paths: &Paths, wrapped: &Wrapped, store: &Store) -> String {
    let config = load_config(&paths.your_omarchy_config());
    let dates = store.dates();
    let mut out = String::new();

    out.push_str("Your Omarchy — environment check\n\n");
    out.push_str(&format!("{:<22}{}\n", "Omarchy", omarchy_version()));
    out.push_str(&format!(
        "{:<22}{}\n",
        "Hyprland socket",
        match hypr_socket() {
            Some(path) => format!("ok ({})", path.display()),
            None => "missing — focus tracking will not work".into(),
        }
    ));
    out.push_str(&format!(
        "{:<22}{}\n",
        "Tracker service",
        service_state("your-omarchy-track")
    ));
    out.push_str(&format!(
        "{:<22}{} · {}",
        "Store",
        store.root().display(),
        count(dates.len(), "day")
    ));
    if let (Some(first), Some(last)) = (dates.first(), dates.last()) {
        out.push_str(&format!(
            "\n{:<22}{} → {}",
            "",
            first.format("%Y-%m-%d"),
            last.format("%Y-%m-%d")
        ));
    }
    out.push('\n');

    let measured = store
        .days()
        .iter()
        .filter(|day| day.sources.values().any(|source| source == MEASURED))
        .count();
    out.push_str(&format!(
        "{:<22}{} measured, {} backfilled\n\n",
        "Coverage",
        count(measured, "day"),
        count(dates.len().saturating_sub(measured), "day")
    ));

    out.push_str("Sources\n");
    out.push_str(&format!(
        "  {:<18}{}\n",
        "pacman",
        if wrapped.pacman.installs > 0 {
            format!(
                "{} installs, {} upgrades",
                wrapped.pacman.installs, wrapped.pacman.upgrades
            )
        } else {
            "no log found".into()
        }
    ));
    out.push_str(&format!(
        "  {:<18}{} repos, {} authored commits\n",
        "git", wrapped.git.repos, wrapped.git.commits
    ));
    out.push_str(&format!(
        "  {:<18}{} of screen time\n",
        "screentime",
        count(wrapped.screen.days_tracked, "day")
    ));
    out.push_str(&format!(
        "  {:<18}{} clipboard items, {} plugins\n",
        "omarchy state",
        wrapped.shell.clipboard_items,
        wrapped.plugins.all.len()
    ));
    out.push_str(&format!(
        "  {:<18}{} agents active\n",
        "agents",
        wrapped.agents.active_agents()
    ));

    out.push_str("\nOptional tools\n");
    for (tool, hint) in [
        ("git", None),
        ("fc-list", None),
        (
            "wl-copy",
            Some("install wl-clipboard for clipboard copying"),
        ),
        (
            "rsvg-convert",
            Some("install librsvg for PNG image exporting"),
        ),
        ("notify-send", None),
        ("systemctl", None),
    ] {
        let status = if which(tool) {
            "ok".to_string()
        } else {
            match hint {
                Some(hint) => format!("missing ({hint})"),
                None => "missing".to_string(),
            }
        };
        out.push_str(&format!("  {:<18}{}\n", tool, status));
    }

    out.push_str("\nSettings\n");
    out.push_str(&format!(
        "  {:<18}{}\n",
        "window titles",
        if config.store_titles {
            "on"
        } else {
            "off (privacy default)"
        }
    ));
    out.push_str(&format!(
        "  {:<18}{}\n",
        "raw events kept",
        count(config.retention_days as usize, "day")
    ));

    let mut warnings: Vec<String> = Vec::new();
    if hypr_socket().is_none() {
        warnings.push("no Hyprland socket: focus time will stay empty".into());
    }
    if service_state("your-omarchy-track") != "active" {
        warnings.push(
            "tracker is not running: `systemctl --user enable --now your-omarchy-track`".into(),
        );
    }
    if dates.is_empty() {
        warnings.push("store is empty: run `your-omarchy backfill`".into());
    }
    if !warnings.is_empty() {
        out.push_str("\nWarnings\n");
        for warning in warnings {
            out.push_str(&format!("  ! {warning}\n"));
        }
    }

    out
}

pub fn run_backfill(paths: &Paths, store: &Store) -> String {
    let report = backfill::run(paths, store);
    if report.days_written == 0 {
        return "Backfill: nothing new. Every day is already measured or filled.\n".into();
    }

    let sources = report
        .sources
        .iter()
        .map(|(source, days)| format!("{source} {days}d"))
        .collect::<Vec<_>>()
        .join(" · ");

    format!(
        "Backfill: {} days ({} → {}).\nSources: {}\nEvery value is tagged `backfilled` and will never overwrite measured data.\n",
        report.days_written,
        report
            .first
            .map(|date| date.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
        report
            .last
            .map(|date| date.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
        if sources.is_empty() { "nothing".into() } else { sources }
    )
}

/// Runs from the weekly timer: a notification only when last week has substance.
pub fn notify_week(paths: &Paths) -> String {
    let store = Store::at(paths.your_omarchy_state());
    let week = Period::week_of(chrono::Local::now().date_naive()).previous();
    let summary = summary::load(&store, week);

    if summary.days.is_empty()
        || (summary.focus_total == 0 && summary.commits == 0 && summary.installs == 0)
    {
        return String::new();
    }

    let message = format!(
        "{} · {} focused · {} commits",
        week.short(),
        span_seconds(summary.focus_total),
        summary.commits
    );

    let sent = std::process::Command::new("notify-send")
        .args(["-a", "Your Omarchy", "Your week is ready", &message])
        .status()
        .map(|status| status.success())
        .unwrap_or(false);

    if sent {
        format!("notified: {message}\n")
    } else {
        format!("{message}\n(notify-send unavailable; message above)\n")
    }
}

pub fn parse_period(kind: &str, value: Option<&str>) -> Result<Period, String> {
    let today = chrono::Local::now().date_naive();
    match kind {
        "week" => {
            let date = match value {
                Some(value) => chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
                    .map_err(|_| format!("`{value}` is not a date (YYYY-MM-DD)"))?,
                None => today,
            };
            Ok(Period::week_of(date))
        }
        "month" => {
            let date = match value {
                Some(value) if value.len() == 7 => {
                    chrono::NaiveDate::parse_from_str(&format!("{value}-01"), "%Y-%m-%d")
                        .map_err(|_| format!("`{value}` is not a month (YYYY-MM)"))?
                }
                Some(value) => chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
                    .map_err(|_| format!("`{value}` is not a date (YYYY-MM-DD)"))?,
                None => today,
            };
            Ok(Period::month_of(date))
        }
        "year" => {
            let year = match value {
                Some(value) => value
                    .parse::<i32>()
                    .map_err(|_| format!("`{value}` is not a year (YYYY)"))?,
                None => today.year(),
            };
            Ok(Period::year_of(year))
        }
        other => Err(format!("unknown period `{other}`; use week, month or year")),
    }
}

fn omarchy_version() -> String {
    std::process::Command::new("omarchy")
        .arg("version")
        .output()
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|version| !version.is_empty())
        .unwrap_or_else(|| "not found".into())
}

fn hypr_socket() -> Option<std::path::PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    let signature = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
    let path = Path::new(&runtime)
        .join("hypr")
        .join(signature)
        .join(".socket2.sock");
    path.exists().then_some(path)
}

fn service_state(unit: &str) -> String {
    std::process::Command::new("systemctl")
        .args(["--user", "is-active", unit])
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .unwrap_or_else(|_| "unknown".into())
}

fn count(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

fn which(tool: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(tool).is_file()))
        .unwrap_or(false)
}

pub fn usage() -> &'static str {
    "\
Your Omarchy

  your-omarchy                     open the deck
  your-omarchy --version           print the version
  your-omarchy --windowed          open it in a window
  your-omarchy --no-animate        disable slide and aurora motion
  your-omarchy --settings          open straight to settings & permissions
  your-omarchy --slide 7           jump to a slide
  your-omarchy recap week          this week's deck
  your-omarchy recap month         this month's deck
  your-omarchy recap year          the yearly Wrapped deck
  your-omarchy recap week --period 2026-11-16
  your-omarchy recap month --period 2026-10
  your-omarchy recap year --period 2025
  your-omarchy tui                 interactive deck for SSH or a headless terminal
  your-omarchy tui week            the same terminal deck, for a period
  your-omarchy recap week --cli    render a period deck in the terminal
  your-omarchy setup               run first-run setup again
  your-omarchy notify              weekly reminder (used by the timer)
  your-omarchy doctor              check sources, tracker and optional tools
  your-omarchy backfill            rebuild daily rollups from history
  your-omarchy --export <path>     write the yearly 1080x1350 share card
  your-omarchy --export <path> --format story|square|banner|terminal|all
  your-omarchy recap week --export ~/week
  your-omarchy recap month --export ~/month
"
}

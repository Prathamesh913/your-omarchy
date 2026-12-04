use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use chrono::{Datelike, Local, NaiveDate};
use your_omarchy_core::period::Period;
use your_omarchy_core::store::{load_config, Store};
use your_omarchy_core::summary::{self, delta};
use your_omarchy_core::text::{
    full_date, hour_label, month_day, span_minutes, span_seconds, thousands,
};
use your_omarchy_core::Wrapped;

/// Below this the "most used apps" slide would be a rounding error.
const MIN_TRACKED_MINUTES: u32 = 5;

/// One day in the heatmap. The date and the day's apps travel with the cells so
/// the deck can answer a hover without looking anything up again.
#[derive(Debug, Clone, Default)]
pub struct HeatmapDay {
    pub label: String,
    pub date: Option<NaiveDate>,
    /// 24 hourly buckets, minutes active.
    pub buckets: Vec<u32>,
    /// (app label, focused seconds) for the day, already sorted.
    pub top_apps: Vec<(String, u64)>,
    /// False for days before screen tracking began. The year view keeps the
    /// full install range so the empty weeks are visible, not skipped.
    pub measured: bool,
}

/// One event on the "spine" timeline. The short date is what the line shows;
/// the full date is for the popover.
#[derive(Debug, Clone)]
pub struct SpineEvent {
    pub date: String,
    pub full_date: String,
    pub title: String,
    pub detail: String,
    pub major: bool,
}

#[derive(Debug, Clone)]
pub enum Slide {
    Cover {
        hostname: String,
        days: String,
        year: i32,
    },
    DayZero {
        date: String,
        time: String,
        days: String,
    },
    FirstLight {
        date: String,
        time: String,
    },
    FirstApp {
        name: String,
        date: String,
    },
    Packages {
        installs: u64,
        upgrades: u64,
        aur: u64,
        apps: String,
    },
    InstallDay {
        date: String,
        count: u64,
        second: String,
        second_count: u64,
        aur: u64,
        caption: String,
    },
    Shipped {
        commits: u64,
        repos: u64,
        projects: u64,
        top: Vec<(String, usize, usize)>,
        languages: Vec<(String, usize)>,
        last: String,
    },
    Binds {
        total: u64,
        modifiers: Vec<(String, usize)>,
        actions: Vec<(String, usize)>,
    },
    Toolkit {
        scripts: u64,
        nvim: u64,
        units: u64,
        fonts: u64,
    },
    Clipboard {
        items: u64,
        images: u64,
        /// (kind, preview, capturedAt) for the newest entries.
        recent_items: Vec<(String, String, String)>,
        /// Entries observed while tracking; 0 on a fresh machine.
        copies: u64,
    },
    FirstPlugin {
        name: String,
        author: String,
        date: String,
        has_more: bool,
    },
    Garden {
        rows: Vec<(String, String)>,
        installed: String,
    },
    Heatmap {
        /// One entry per day column (or row, in week view).
        columns: Vec<HeatmapDay>,
        max: u32,
        total: String,
        span: String,
        busiest: String,
        title: String,
        /// Weeks read better with days as rows and hours across the top.
        days_as_rows: bool,
        /// The yearly deck gets a seven-row calendar instead of 24-hour rows.
        yearly: bool,
    },
    ScreenTime {
        total: String,
        busiest_date: String,
        busiest: String,
        peak: String,
        latest: String,
        night: String,
        streak: String,
        caption: String,
    },
    Apps {
        /// (label, time, icon)
        rows: Vec<(String, String, Option<std::path::PathBuf>)>,
        caption: String,
    },
    Terminal {
        rows: Vec<(String, String)>,
        commands: u64,
        caption: String,
    },
    Agents {
        name: String,
        tokens: String,
        days: String,
        model: String,
        agents: String,
    },
    Aesthetic {
        theme: String,
        themes: String,
        edits: String,
    },
    Spine {
        events: Vec<SpineEvent>,
        span: String,
    },
    PluginCard {
        kicker: String,
        headline: String,
        caption: String,
        rows: Vec<(String, String)>,
    },
    PeriodCover {
        big: String,
        label: String,
        sub: String,
    },
    Count {
        value: u64,
        unit: String,
        caption: String,
        icon: Option<std::path::PathBuf>,
    },
    Rows {
        headline: String,
        caption: String,
        rows: Vec<(String, String)>,
    },
    /// Workspace dwell time, with the app that owned each desk and its icon.
    Desks {
        headline: String,
        caption: String,
        rows: Vec<(String, String, String, Option<std::path::PathBuf>)>,
    },
    /// Shown on a machine that is too new for the other slides to have data.
    GatheringSignals {
        headline: String,
        caption: String,
        rows: Vec<(String, String)>,
    },
    Outro {
        headline: String,
        sub: String,
        rows: Vec<(String, String)>,
    },
    Empty {
        headline: String,
        body: String,
    },
    Finale {
        rows: Vec<(String, String)>,
        icons: Vec<Option<std::path::PathBuf>>,
        year: i32,
        hostname: String,
    },
    /// Work vs play breakdown.
    WorkVsPlay {
        play_seconds: u64,
        work_seconds: u64,
        top_games: Vec<(String, String)>,
    },
    Archetype {
        title: String,
        tagline: String,
        criteria: Vec<String>,
        quote: String,
    },
}

impl Slide {
    /// Where this slide's number came from, for the provenance inspector (`i`).
    pub fn source(&self) -> &'static str {
        match self {
            Slide::Cover { .. } => "pacman.log \u{00b7} first line",
            Slide::DayZero { .. } => "pacman.log \u{00b7} first [PACMAN] line",
            Slide::FirstLight { .. } => "pacman.log \u{00b7} first user command",
            Slide::FirstApp { .. } => "pacman.log \u{00b7} first `pacman -U` or small `-S`",
            Slide::Packages { .. } => "pacman.log \u{00b7} [ALPM] installed/upgraded",
            Slide::InstallDay { .. } => "pacman.log \u{00b7} installs grouped by day",
            Slide::FirstPlugin { .. } => "~/.config/omarchy/plugins/*/manifest.json",
            Slide::Garden { .. } => "plugin manifests \u{00b7} author matches git USER",
            Slide::Heatmap { yearly, .. } => {
                if *yearly {
                    "daily store + ~/.local/state/screentime.json"
                } else {
                    "~/.local/state/screentime.json (omasot)"
                }
            }
            Slide::ScreenTime { .. } => "daily store + ~/.local/state/screentime.json",
            Slide::Apps { .. } => "~/.local/state/your-omarchy/events.jsonl",
            Slide::Desks { .. } => "your-omarchy store \u{00b7} workspace_focus",
            Slide::Terminal { .. } => "~/.bash_history",
            Slide::Shipped { .. } => "~/Projects/*/.git \u{00b7} authored commits",
            Slide::Binds { .. } => "~/.config/hypr/bindings.conf",
            Slide::Toolkit { .. } => "~/.local/bin, lazy-lock.json, user units, user fonts",
            Slide::Clipboard { .. } => "~/.local/state/omarchy/clipboard-history.json",
            Slide::Agents { .. } => "~/.local/state/omarchy/agents/usage/*.json",
            Slide::Aesthetic { .. } => "~/.local/state/omarchy/current/theme + hypr",
            Slide::Archetype { .. } => "all of the above, combined",
            Slide::Spine { .. } => "pacman.log + plugin dates + git + today",
            Slide::Rows { .. } => "derived from the store",
            Slide::Count { .. } => "derived from the store",
            Slide::Outro { .. } => "period summary",
            Slide::Empty { .. } => "no data for this period",
            Slide::PeriodCover { .. } => "period metadata",
            Slide::Finale { .. } => "all of the above",
            Slide::GatheringSignals { .. } => "first-run state",
            Slide::PluginCard { .. } => "plugin-provided",
            Slide::WorkVsPlay { .. } => "focus intervals \u{00b7} game classes",
        }
    }

    pub fn kicker(&self) -> &str {
        match self {
            Slide::Cover { .. } => "YOUR OMARCHY",
            Slide::DayZero { .. } => "DAY ZERO",
            Slide::FirstLight { .. } => "FIRST LIGHT",
            Slide::FirstApp { .. } => "FIRST APP",
            Slide::Packages { .. } => "THE HABIT",
            Slide::InstallDay { .. } => "ONE DAY",
            Slide::Shipped { .. } => "YOU SHIPPED",
            Slide::Binds { .. } => "YOUR KEYS",
            Slide::Toolkit { .. } => "THE TOOLKIT",
            Slide::Clipboard { .. } => "THE CLIPBOARD",
            Slide::FirstPlugin { .. } => "FIRST PLUGIN",
            Slide::Garden { .. } => "THE GARDEN",
            Slide::Heatmap { .. } => "THE SHAPE",
            Slide::ScreenTime { .. } => "SCREEN TIME",
            Slide::Apps { .. } => "MOST USED",
            Slide::Terminal { .. } => "THE TERMINAL",
            Slide::Agents { .. } => "CO-PILOTS",
            Slide::Aesthetic { .. } => "THE LOOK",
            Slide::PeriodCover { .. } => "YOUR OMARCHY",
            Slide::Count { .. } => "THE NUMBERS",
            Slide::Desks { .. } => "YOUR DESKS",
            Slide::Rows { headline, .. } => match headline.as_str() {
                "The soundtrack" => "THE SOUNDTRACK",
                "The churn" => "THE HOURS",
                _ => "NEW THINGS",
            },
            Slide::GatheringSignals { .. } => "GATHERING SIGNALS",
            Slide::Outro { .. } => "THAT'S A WRAP",
            Slide::Empty { .. } => "NOT YET",
            Slide::Spine { .. } => "THE YEAR",
            Slide::PluginCard { kicker, .. } => kicker,
            Slide::WorkVsPlay { .. } => "WORK VS PLAY",
            Slide::Finale { .. } => "THAT'S A WRAP",
            Slide::Archetype { .. } => "YOUR ARCHETYPE",
        }
    }
}

pub fn build(wrapped: &Wrapped, paths: &your_omarchy_core::Paths) -> Vec<Slide> {
    let mut slides = Vec::new();
    let year = wrapped
        .installed_at
        .map(|at| at.with_timezone(&Local).year())
        .unwrap_or_else(|| Local::now().year());
    let days = wrapped.days_since_install();
    let who = display_name(wrapped, paths);

    slides.push(Slide::Cover {
        hostname: who.clone(),
        days: days.map(thousands_signed).unwrap_or_else(|| "?".into()),
        year,
    });

    if let Some(installed) = wrapped.installed_at {
        // The live ISO logged this in UTC before Omarchy switched the clock to IST.
        // Converting it would invent a 5am install, so keep the recorded offset.
        slides.push(Slide::DayZero {
            date: full_date(installed.date_naive()),
            time: installed.format("%H:%M").to_string(),
            days: days.map(thousands_signed).unwrap_or_else(|| "?".into()),
        });
    }

    if let Some(first) = wrapped.pacman.omarchy_at {
        let local = first.with_timezone(&Local);
        slides.push(Slide::FirstLight {
            date: full_date(local.date_naive()),
            time: local.format("%H:%M").to_string(),
        });
    }

    if let Some(app) = &wrapped.pacman.first_app {
        let date = wrapped
            .pacman
            .first_app_at
            .map(|at| month_day(at.with_timezone(&Local).date_naive()))
            .unwrap_or_default();
        slides.push(Slide::FirstApp {
            name: app.clone(),
            date,
        });
    }

    if wrapped.pacman.installs > 0 {
        slides.push(Slide::Packages {
            installs: wrapped.pacman.installs as u64,
            upgrades: wrapped.pacman.upgrades as u64,
            aur: wrapped.pacman.aur_packages.len() as u64,
            apps: thousands(wrapped.system.desktop_apps as u64),
        });
    }

    // A machine that has barely been used has nothing for the focus, app and
    // flow slides to say yet. Explain what is coming instead of shipping a
    // three-slide deck that looks broken.
    if is_cold_start(wrapped) {
        slides.push(gathering_signals());
    }

    if let Some((day, count)) = wrapped.pacman.busiest_day {
        let mut days: Vec<(NaiveDate, usize)> = wrapped
            .pacman
            .per_day
            .iter()
            .map(|(day, count)| (*day, *count))
            .collect();
        days.sort_by_key(|a| std::cmp::Reverse(a.1));
        let second = days.get(1).copied().unwrap_or((day, 0));
        slides.push(Slide::InstallDay {
            date: full_date(day),
            count: count as u64,
            second: month_day(second.0),
            second_count: second.1 as u64,
            aur: wrapped.pacman.aur_packages.len() as u64,
            caption: install_day_caption(count as u64),
        });
    }

    if let Some(plugin) = wrapped.plugins.first() {
        slides.push(Slide::FirstPlugin {
            name: plugin.name.clone(),
            author: author_label(&plugin.author),
            date: plugin
                .installed_at
                .map(|at| month_day(at.date_naive()))
                .unwrap_or_default(),
            has_more: wrapped.plugins.all.len() > 1,
        });
    }

    if !wrapped.plugins.authored.is_empty() {
        let rows = wrapped
            .plugins
            .authored
            .iter()
            .map(|plugin| {
                (
                    plugin.name.clone(),
                    plugin
                        .installed_at
                        .map(|at| month_day(at.date_naive()))
                        .unwrap_or_default(),
                )
            })
            .collect();
        slides.push(Slide::Garden {
            rows,
            installed: thousands(wrapped.plugins.all.len() as u64),
        });
    }

    let screen = &wrapped.screen;
    if !screen.days.is_empty() {
        let store = Store::at(paths.your_omarchy_state());
        let start = wrapped
            .installed_at
            .map(|at| at.date_naive())
            .or(screen.first_day)
            .unwrap_or_else(|| Local::now().date_naive());
        let end = screen.last_day.unwrap_or_else(|| Local::now().date_naive());
        let mut columns = Vec::new();
        let mut date = start;
        while date <= end {
            let hours = screen.days.get(&date);
            let mut row = vec![0u32; 24];
            if let Some(hours) = hours {
                for (hour, minutes) in hours {
                    if (*hour as usize) < 24 {
                        row[*hour as usize] = *minutes;
                    }
                }
            }
            let measured = hours.is_some();
            let top_apps = if measured {
                store
                    .day(date)
                    .map(|day| top_apps(&day.focus, 4))
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            columns.push(HeatmapDay {
                label: month_day(date),
                date: Some(date),
                buckets: row,
                top_apps,
                measured,
            });
            date += chrono::Duration::days(1);
        }
        let max = columns
            .iter()
            .filter(|day| day.measured)
            .map(|day| day.buckets.iter().sum::<u32>())
            .max()
            .unwrap_or(1)
            .max(1);
        let span = format!("{} → {}", month_day(start), month_day(end));
        slides.push(Slide::Heatmap {
            columns,
            max,
            total: span_minutes(screen.total_minutes),
            span,
            busiest: screen
                .busiest_day
                .map(|(day, minutes)| format!("{} · {}", month_day(day), span_minutes(minutes)))
                .unwrap_or_default(),
            title: "The shape of your year".into(),
            days_as_rows: false,
            yearly: true,
        });
    }
    if screen.total_minutes > 0 {
        slides.push(Slide::ScreenTime {
            total: span_minutes(screen.total_minutes),
            busiest_date: screen
                .busiest_day
                .map(|(day, _)| month_day(day))
                .unwrap_or_default(),
            busiest: screen
                .busiest_day
                .map(|(_, minutes)| span_minutes(minutes))
                .unwrap_or_default(),
            peak: screen
                .peak_hour
                .map(|(hour, _)| hour_label(hour))
                .unwrap_or_default(),
            latest: screen.latest_hour.map(hour_label).unwrap_or_default(),
            night: format!("{:.0}", screen.night_share * 100.0),
            streak: screen.longest_streak.to_string(),
            caption: screen_caption(screen.night_share, screen.latest_hour),
        });
    }

    if wrapped.tracked_minutes_total() >= MIN_TRACKED_MINUTES {
        let rows = merged_focus(
            paths,
            wrapped
                .apps
                .iter()
                .filter(|usage| {
                    usage.seconds >= 60 && !your_omarchy_core::text::is_self_app(&usage.app)
                })
                .map(|usage| (usage.app.clone(), usage.seconds)),
            5,
        )
        .into_iter()
        .map(|(name, seconds, icon)| (name, span_seconds(seconds), icon))
        .collect::<Vec<_>>();
        if !rows.is_empty() {
            let game_seconds: u64 = wrapped
                .apps
                .iter()
                .filter(|usage| {
                    let lower = usage.app.to_lowercase();
                    ["heroic", "gamescope", "steam", "lutris", "wine", "proton"]
                        .iter()
                        .any(|needle| lower.contains(needle))
                })
                .map(|usage| usage.seconds)
                .sum();
            let focus_total = wrapped.tracked_minutes_total() as u64 * 60;
            let work_seconds = focus_total.saturating_sub(game_seconds);
            let play_share = if focus_total > 0 {
                game_seconds as f32 / focus_total as f32 * 100.0
            } else {
                0.0
            };

            let play_note = if play_share >= 5.0 {
                format!(" {play_share:.0}% of it was play.")
            } else {
                String::new()
            };
            let tracked_span = match (wrapped.focus_first_day, wrapped.focus_last_day) {
                (Some(first), Some(last)) => {
                    format!(" ({} → {})", month_day(first), month_day(last))
                }
                _ => String::new(),
            };
            slides.push(Slide::Apps {
                rows,
                caption: format!(
                    "{} of focused time since tracking began{}.{}",
                    span_minutes(wrapped.tracked_minutes_total()),
                    tracked_span,
                    play_note
                ),
            });

            if game_seconds >= 30 * 60 {
                let top_games: Vec<(String, String)> = merged_focus(
                    paths,
                    wrapped
                        .apps
                        .iter()
                        .filter(|usage| {
                            let lower = usage.app.to_lowercase();
                            ["heroic", "gamescope", "steam", "lutris", "wine", "proton"]
                                .iter()
                                .any(|needle| lower.contains(needle))
                        })
                        .map(|usage| (usage.app.clone(), usage.seconds)),
                    5,
                )
                .into_iter()
                .map(|(name, seconds, _)| (name, span_seconds(seconds)))
                .collect();
                slides.push(Slide::WorkVsPlay {
                    play_seconds: game_seconds,
                    work_seconds,
                    top_games,
                });
            }
        }
    }

    if let Some(flow) = &wrapped.longest_flow {
        if flow.seconds >= 30 * 60 {
            slides.push(Slide::Count {
                value: flow.minutes(),
                unit: "minutes".into(),
                caption: format!(
                    "your longest unbroken flow, mostly in {} on {}.",
                    app_label_with(paths, &flow.main_app),
                    full_date(flow.date)
                ),
                icon: your_omarchy_core::icons::lookup(paths, &flow.main_app).icon,
            });
        }
    }

    if !wrapped.workspaces.is_empty() {
        let rows = wrapped
            .workspaces
            .iter()
            .take(5)
            .map(|(workspace, seconds)| {
                let app = wrapped
                    .workspace_roles
                    .iter()
                    .find(|(name, _, _)| name == workspace)
                    .map(|(_, app, _)| app.clone())
                    .unwrap_or_default();
                let looked = if app.is_empty() {
                    None
                } else {
                    Some(your_omarchy_core::icons::lookup(paths, &app))
                };
                (
                    workspace_label(workspace),
                    span_seconds(*seconds),
                    looked
                        .as_ref()
                        .map(|app| app.name.clone())
                        .unwrap_or_default(),
                    looked.and_then(|app| app.icon),
                )
            })
            .collect();
        slides.push(Slide::Desks {
            headline: "Where you worked".into(),
            caption: match wrapped.workspaces.first() {
                Some((workspace, seconds)) => format!(
                    "{} led with {} of awake time. The app that owned each desk is beside it.",
                    workspace_label(workspace),
                    span_seconds(*seconds)
                ),
                None => "Dwell time per workspace, and the app that owned it.".into(),
            },
            rows,
        });
    }

    // Browser media (YouTube, Spotify web, etc.) is not "your soundtrack" — it is
    // whatever happened to be open. Filter it out, and relabel the slide "media"
    // instead of "music" when the remaining time is thin.
    let non_browser_seconds: u64 = wrapped
        .media_players
        .iter()
        .filter(|(player, _)| {
            let lower = player.to_lowercase();
            ![
                "firefox",
                "chrome",
                "chromium",
                "zen",
                "safari",
                "edge",
                "browser",
                "mozilla",
                "spotify-web",
                "ardia",
                "opera",
                "brave",
                "vivaldi",
                "tor",
                "lynx",
                "w3m",
                "elinks",
                "surf",
                "epiphany",
                "midori",
                "falkon",
                "konqueror",
                "dillo",
                "netsurf",
                "qutebrowser",
                "waterfox",
                "librewolf",
                "floorp",
                "baserow",
            ]
            .iter()
            .any(|needle| lower.contains(needle))
        })
        .map(|(_, seconds)| *seconds)
        .sum();
    let show_media = non_browser_seconds >= 10 * 60;
    if show_media {
        let mut rows: Vec<(String, String)> = wrapped
            .media_artists
            .iter()
            .take(5)
            .map(|(artist, seconds)| (artist.clone(), span_seconds(*seconds)))
            .collect();
        if rows.is_empty() {
            rows = wrapped
                .media_titles
                .iter()
                .take(5)
                .map(|(title, seconds)| (title.clone(), span_seconds(*seconds)))
                .collect();
        }
        if !rows.is_empty() {
            // Only count non-browser players for the total.
            let non_browser_player = wrapped
                .media_players
                .iter()
                .filter(|(player, _)| {
                    let lower = player.to_lowercase();
                    ![
                        "firefox",
                        "chrome",
                        "chromium",
                        "zen",
                        "safari",
                        "edge",
                        "browser",
                        "mozilla",
                        "spotify-web",
                    ]
                    .iter()
                    .any(|needle| lower.contains(needle))
                })
                .max_by_key(|(_, seconds)| *seconds)
                .map(|(player, _)| player.clone());
            let player = non_browser_player
                .as_ref()
                .map(|player| format!(" · via {player}"))
                .unwrap_or_default();
            // Only show "Most played" if it looks like a real track, not a
            // YouTube video title (>80 chars or contains "http").
            let top = wrapped
                .media_titles
                .first()
                .map(|(title, _)| title.clone())
                .unwrap_or_default();
            let show_track = !top.is_empty() && top.len() <= 80 && !top.contains("http");
            let caption = if show_track {
                format!(
                    "{} of playback counted from MPRIS players{player}. Most played: {top}.",
                    span_seconds(non_browser_seconds)
                )
            } else {
                format!(
                    "{} of playback counted from MPRIS players{player}.",
                    span_seconds(non_browser_seconds)
                )
            };
            slides.push(Slide::Rows {
                headline: "The soundtrack".into(),
                caption,
                rows,
            });
        }
    }

    if wrapped.git.commits > 0 {
        slides.push(Slide::Shipped {
            commits: wrapped.git.commits as u64,
            repos: wrapped.git.repos as u64,
            projects: wrapped.git.project_count as u64,
            top: wrapped
                .git
                .projects
                .iter()
                .map(|project| (project.name.clone(), project.commits, project.checkouts))
                .collect(),
            languages: wrapped.git.languages.clone(),
            last: wrapped.git.last_commit.map(month_day).unwrap_or_default(),
        });
    }

    if wrapped.git.added > 0 || wrapped.git.deleted > 0 {
        let mut rows = vec![
            ("Lines added".to_string(), thousands(wrapped.git.added)),
            ("Lines removed".to_string(), thousands(wrapped.git.deleted)),
        ];
        let by_time = wrapped.git.by_time;
        for (label, count) in [
            ("Morning", by_time.morning),
            ("Afternoon", by_time.afternoon),
            ("Evening", by_time.evening),
            ("Night", by_time.night),
        ] {
            if count > 0 {
                rows.push((format!("{label} commits"), thousands(count as u64)));
            }
        }
        let caption = match by_time.busiest() {
            Some((window, count)) => {
                format!("Most of your commits landed in the {window} ({count}).")
            }
            None => "Code churn across your authored commits.".into(),
        };
        slides.push(Slide::Rows {
            headline: "The churn".into(),
            caption,
            rows,
        });
    }

    if wrapped.system.binds > 0 {
        slides.push(Slide::Binds {
            total: wrapped.system.binds as u64,
            modifiers: wrapped
                .system
                .bind_modifiers
                .iter()
                .take(4)
                .cloned()
                .collect(),
            actions: wrapped
                .system
                .bind_actions
                .iter()
                .take(4)
                .cloned()
                .collect(),
        });
    }

    if wrapped.system.user_scripts > 0 {
        slides.push(Slide::Toolkit {
            scripts: wrapped.system.user_scripts as u64,
            nvim: wrapped.system.nvim_plugins as u64,
            units: wrapped.system.user_units as u64,
            fonts: wrapped.system.fonts as u64,
        });
    }

    if wrapped.shell.clipboard_items > 0 {
        slides.push(Slide::Clipboard {
            items: wrapped.shell.clipboard_items as u64,
            images: wrapped.shell.clipboard_images as u64,
            recent_items: wrapped.shell.clipboard_recent.clone(),
            copies: wrapped.clipboard_copies,
        });
    }

    if !wrapped.shell.top_commands.is_empty() {
        slides.push(Slide::Terminal {
            rows: wrapped
                .shell
                .top_commands
                .iter()
                .take(6)
                .map(|(command, count)| (command.clone(), count.to_string()))
                .collect(),
            commands: wrapped.shell.commands as u64,
            caption: terminal_caption(&wrapped.shell.top_commands),
        });
    }

    if let Some(agent) = wrapped.agents.busiest() {
        let models: BTreeSet<&str> = agent
            .top_model
            .iter()
            .map(|(model, _)| model.as_str())
            .collect();
        slides.push(Slide::Agents {
            name: agent.name.clone(),
            tokens: your_omarchy_core::text::compact(agent.tokens),
            days: thousands(agent.active_days as u64),
            model: models
                .into_iter()
                .next()
                .unwrap_or("a local model")
                .to_string(),
            agents: wrapped.agents.active_agents().to_string(),
        });
    }

    if !wrapped.system.theme.is_empty() {
        slides.push(Slide::Aesthetic {
            theme: title_case(&wrapped.system.theme),
            themes: thousands(wrapped.system.wallpapers.len() as u64),
            edits: thousands(wrapped.system.config_edits as u64),
        });
    }

    slides.push(archetype_slide(wrapped.archetype()));
    append_plugin_cards(&mut slides, paths);

    let mut events: Vec<(NaiveDate, String, String, bool)> = Vec::new();
    if let Some(installed) = wrapped.installed_at {
        events.push((
            installed.date_naive(),
            "Disk wiped".into(),
            "day zero".into(),
            true,
        ));
    }
    if let Some(first_light) = wrapped.pacman.omarchy_at {
        events.push((
            first_light.date_naive(),
            "First light".into(),
            "Omarchy boots".into(),
            false,
        ));
    }
    if let Some(plugin) = wrapped.plugins.first() {
        if let Some(at) = plugin.installed_at {
            events.push((
                at.date_naive(),
                plugin.name.clone(),
                "first plugin".into(),
                false,
            ));
        }
    }

    if let Some((day, count)) = wrapped.pacman.busiest_day {
        events.push((
            day,
            format!("{count} packages"),
            "biggest install day".into(),
            false,
        ));
    }

    if let Some(commit_date) = wrapped.git.first_commit {
        events.push((
            commit_date,
            "First commit".into(),
            "you started shipping".into(),
            false,
        ));
    }
    for plugin in &wrapped.plugins.authored {
        if let Some(at) = plugin.installed_at {
            events.push((
                at.date_naive(),
                plugin.name.clone(),
                "you wrote it".into(),
                true,
            ));
        }
    }
    events.push((
        Local::now().date_naive(),
        "Today".into(),
        "still here".into(),
        true,
    ));
    events.sort_by_key(|(date, _, _, _)| *date);
    // A machine's story starts at day zero. Git history can predate the disk
    // wipe when the user has older repositories; those commits are not events
    // in this timeline.
    if let Some(installed) = wrapped.installed_at {
        let day_zero = installed.date_naive();
        events.retain(|(date, _, _, _)| *date >= day_zero);
    }
    events.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);

    if events.len() > 2 {
        let first = events
            .first()
            .map(|(date, _, _, _)| *date)
            .unwrap_or_default();
        let last = events
            .last()
            .map(|(date, _, _, _)| *date)
            .unwrap_or_default();
        let span = if first == last {
            month_day(first)
        } else {
            format!("{} → {}", month_day(first), month_day(last))
        };
        slides.push(Slide::Spine {
            events: events
                .into_iter()
                .map(|(date, title, detail, major)| SpineEvent {
                    date: month_day(date),
                    full_date: full_date(date),
                    title,
                    detail,
                    major,
                })
                .collect(),
            span,
        });
    }

    // Honest accounting: what this deck cannot see.
    let mut blind_spots: Vec<String> = Vec::new();
    if wrapped.tracked_minutes_total() == 0 {
        blind_spots.push("App focus time started only when the tracker did.".into());
    } else if wrapped.days_since_install().unwrap_or(0) > 90 {
        blind_spots
            .push("App focus is measured from when the tracker started, not from day one.".into());
    }
    if wrapped.shell.commands == 0 {
        blind_spots.push("No shell history found, so terminal habits are a guess.".into());
    }
    if wrapped.screen.days_tracked == 0 {
        blind_spots.push("Screen time has no data yet.".into());
    }
    if !blind_spots.is_empty() {
        slides.push(Slide::Rows {
            headline: "What we couldn't see".into(),
            caption: "The limits of a recap built from files.".into(),
            rows: blind_spots
                .iter()
                .map(|s| (s.clone(), String::new()))
                .collect(),
        });
    }

    let mut rows: Vec<(String, String)> = Vec::new();
    if let Some(days) = days {
        rows.push(("Days on Omarchy".into(), days.to_string()));
    }
    rows.push((
        "Packages installed".into(),
        thousands(wrapped.pacman.installs as u64),
    ));
    rows.push((
        "Plugins authored".into(),
        wrapped.plugins.authored.len().to_string(),
    ));
    if wrapped.git.commits > 0 {
        rows.push((
            "Commits written".into(),
            thousands(wrapped.git.commits as u64),
        ));
    }
    if screen.total_minutes > 0 {
        rows.push((
            "Screen time tracked".into(),
            span_minutes(screen.total_minutes),
        ));
    }
    if !wrapped.apps.is_empty() {
        rows.push((
            "Most used app".into(),
            wrapped
                .apps
                .first()
                .map(|app| app_label_with(paths, &app.app))
                .unwrap_or_default(),
        ));
    }
    if wrapped.screen.longest_streak > 0 {
        rows.push((
            "Longest streak".into(),
            format!("{} days", wrapped.screen.longest_streak),
        ));
    }
    let icons = merged_focus(
        paths,
        wrapped
            .apps
            .iter()
            .filter(|usage| !your_omarchy_core::text::is_self_app(&usage.app))
            .map(|usage| (usage.app.clone(), usage.seconds)),
        6,
    )
    .into_iter()
    .map(|(_, _, icon)| icon)
    .collect();

    slides.push(Slide::Finale {
        rows,
        icons,
        year,
        hostname: host_label(&wrapped.system.hostname),
    });

    slides
}

/// The name on the cover. Explicit config wins, then the account's GECOS
/// name, then the git identity, then the login name, then the hostname.
fn display_name(wrapped: &Wrapped, paths: &your_omarchy_core::Paths) -> String {
    let configured = load_config(&paths.your_omarchy_config()).name;
    resolve_name(&configured, &wrapped.system.user, &wrapped.hostname)
}

/// The same resolver without loading every collector, for period decks.
pub fn user_name_for(paths: &your_omarchy_core::Paths) -> String {
    let configured = load_config(&paths.your_omarchy_config()).name;
    let user = std::env::var("USER").unwrap_or_default();
    let hostname = std::fs::read_to_string("/etc/hostname").unwrap_or_default();
    resolve_name(&configured, user.trim(), hostname.trim())
}

fn resolve_name(configured: &str, user: &str, hostname: &str) -> String {
    if let Some(name) = non_empty(configured) {
        return name;
    }
    if let Some(name) = gecos_name(user) {
        return name;
    }
    if let Some(name) = git_name() {
        return name;
    }
    if let Some(name) = username_name(user) {
        return name;
    }
    if let Some(name) = non_empty(hostname) {
        return title_case(&name);
    }
    "this machine".into()
}

fn non_empty(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

fn gecos_name(user: &str) -> Option<String> {
    let user = user.trim();
    if user.is_empty() {
        return None;
    }
    let output = Command::new("getent")
        .args(["passwd", user])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    let line = raw.lines().next()?;
    let gecos = line.split(':').nth(4)?.trim();
    if gecos.is_empty() || gecos.eq_ignore_ascii_case(user) || gecos.eq_ignore_ascii_case("root") {
        return None;
    }
    // GECOS is `Full Name,Room,Work Phone,Home Phone`; the first field is the name.
    let name = gecos.split(',').next().unwrap_or("").trim();
    source_name(name)
}

fn git_name() -> Option<String> {
    let global = Command::new("git")
        .args(["config", "--global", "user.name"])
        .output()
        .ok()?;
    let name = String::from_utf8_lossy(&global.stdout);
    if let Some(name) = source_name(name.trim()) {
        return Some(name);
    }
    let local = Command::new("git")
        .args(["config", "user.name"])
        .output()
        .ok()?;
    let name = String::from_utf8_lossy(&local.stdout);
    source_name(name.trim())
}

/// A git/GECOS name can itself be a handle (`Prathamesh913`); apply the same
/// conservative suffix rule before title-casing it.
fn source_name(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    non_empty(&title_case(strip_username_suffix(raw)))
}

fn username_name(user: &str) -> Option<String> {
    let user = user.trim();
    if user.is_empty() {
        return None;
    }
    let stem = strip_username_suffix(user);
    let spaced = stem.replace(['_', '.'], " ");
    non_empty(&title_case(&spaced))
}

/// `prathamesh913` is a username with a disambiguator; `dan2` and `user42` are
/// names or handles that happen to end in digits. Only strip a long numeric
/// suffix from a reasonably long stem.
fn strip_username_suffix(user: &str) -> &str {
    let stem = user.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = user.chars().count() - stem.chars().count();
    let stem_len = stem.chars().count();
    if digits >= 3 && stem_len >= 5 {
        stem
    } else {
        user
    }
}

#[cfg(test)]
fn name_from(user: &str) -> String {
    username_name(user).unwrap_or_else(|| "this machine".into())
}

fn author_label(author: &str) -> String {
    let name = author.split('(').next().unwrap_or("").trim();
    if name.is_empty() {
        "Someone".into()
    } else {
        name.to_string()
    }
}

fn host_label(hostname: &str) -> String {
    let trimmed = hostname.trim();
    if trimmed.is_empty() {
        "this machine".into()
    } else {
        title_case(trimmed)
    }
}

fn title_case(text: &str) -> String {
    let mut out = String::new();
    let mut capitalize = true;
    for ch in text.chars() {
        if ch.is_whitespace() || matches!(ch, '-' | '_' | '.' | '\'') {
            out.push(if ch.is_whitespace() { ' ' } else { ch });
            capitalize = true;
        } else if capitalize {
            out.extend(ch.to_uppercase());
            capitalize = false;
        } else {
            out.push(ch);
        }
    }
    out.trim().to_string()
}

/// Window classes are lower-case app ids; slides want "Alacritty", "Zen".
/// Fallback label when no desktop entry is available (heatmap hover cards).
pub fn app_label(class: &str) -> String {
    your_omarchy_core::icons::pretty_class(class)
}

/// Desktop-entry label for a window class. `com.t3tools.T3Code` becomes
/// `T3 Code (Nightly)` instead of a title-cased reverse-DNS string.
pub fn app_label_with(paths: &your_omarchy_core::Paths, class: &str) -> String {
    your_omarchy_core::icons::lookup(paths, class).name
}

/// Different window classes can resolve to the same app. Steam ships
/// `steam` and `steamwebhelper`; both are "Steam" to a person. Merge by the
/// display name so the deck never shows the same row twice.
fn merged_focus(
    paths: &your_omarchy_core::Paths,
    apps: impl Iterator<Item = (String, u64)>,
    limit: usize,
) -> Vec<(String, u64, Option<std::path::PathBuf>)> {
    let mut merged: Vec<(String, u64, Option<std::path::PathBuf>)> = Vec::new();
    for (class, seconds) in apps {
        if seconds == 0 {
            continue;
        }
        let app = your_omarchy_core::icons::lookup(paths, &class);
        match merged.iter_mut().find(|(name, _, _)| name == &app.name) {
            Some((_, total, _)) => *total += seconds,
            None => merged.push((app.name, seconds, app.icon)),
        }
    }
    merged.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    merged.truncate(limit);
    merged
}

/// Hyprland workspace ids are "1", "2", "special", or a custom name.
fn workspace_label(name: &str) -> String {
    let name = name.trim();
    if !name.is_empty() && name.chars().all(|ch| ch.is_ascii_digit()) {
        format!("Workspace {name}")
    } else if name.is_empty() {
        "Unnamed workspace".into()
    } else {
        title_case(name)
    }
}

fn thousands_signed(n: i64) -> String {
    if n >= 0 {
        thousands(n as u64)
    } else {
        format!("-{}", thousands((-n) as u64))
    }
}

fn archetype_slide(profile: your_omarchy_core::ArchetypeProfile) -> Slide {
    Slide::Archetype {
        title: profile.title().to_string(),
        tagline: profile.tagline().to_string(),
        criteria: profile.criteria,
        quote: profile.signature,
    }
}

/// Less than half an hour of tracked use, and either a two-day-old install or
/// no screen time at all: the deck is still filling in.
fn is_cold_start(wrapped: &Wrapped) -> bool {
    let tracked = wrapped.tracked_minutes_total();
    tracked < 30 && (wrapped.days_since_install().unwrap_or(0) < 2 || tracked == 0)
}

/// The onboarding slide for a freshly provisioned machine.
fn gathering_signals() -> Slide {
    Slide::GatheringSignals {
        headline: "The journey has just begun".into(),
        caption: "Your Omarchy has just started listening. Focus time, top apps, flow sessions, and music telemetry will appear here as you work.".into(),
        rows: vec![
            ("Tracker status".into(), "Active & listening".into()),
            ("Storage path".into(), "~/.local/state/your-omarchy".into()),
            (
                "Weekly recap".into(),
                "Available every Monday morning (your-omarchy recap week)".into(),
            ),
        ],
    }
}

/// Moving day gets louder the more packages arrived.
fn install_day_caption(count: u64) -> String {
    match count {
        0..=4 => "A quiet day. Even monoliths begin with a single package.".into(),
        5..=19 => format!("{count} packages. Restraint, or a very specific shopping list."),
        20..=59 => format!("{count} packages in one day. The moving truck only needed one trip."),
        60..=149 => format!("{count} packages. You did not move in; you annexed the machine."),
        _ => "The AUR briefly considered you a threat.".into(),
    }
}

/// Late-night screen time is a personality, not a schedule.
fn screen_caption(night_share: f32, latest: Option<u8>) -> String {
    let night = night_share * 100.0;
    if let Some(hour) = latest.filter(|hour| *hour < 5 && night >= 25.0) {
        format!(
            "Your latest session ran until {}. Sleep is a package you never installed.",
            hour_label(hour)
        )
    } else if night >= 40.0 {
        format!("{night:.0}% of it happened after 10pm. The sun has filed a missing person report.")
    } else if night >= 20.0 {
        format!("{night:.0}% after 10pm. Consistent, if not exactly healthy.")
    } else {
        "Mostly daylight hours. A model citizen, or a very early riser.".into()
    }
}

/// The top command says more about a person than the total does.
fn terminal_caption(top: &[(String, usize)]) -> String {
    let Some((command, count)) = top.first() else {
        return "The ones you reached for without thinking.".into();
    };
    match command.as_str() {
        "clear" => format!(
            "You typed clear {count} times. The terminal was already clean, but your mind needed peace."
        ),
        "git" => format!(
            "{count} git commands. Most of them were status. Trust issues, quantified."
        ),
        "ls" => format!("{count} ls commands. The files had not moved since the last one."),
        "sudo" => {
            format!("{count} sudo commands. With great power comes a lot of retyping.")
        }
        "cd" => format!("{count} cd commands. You were mostly going in circles, elegantly."),
        "nvim" | "vim" => {
            format!("{count} editor launches. Exiting was never the hard part.")
        }
        _ => "The ones you reached for without thinking.".into(),
    }
}

/// The busiest apps of one day, for the heatmap hover card.
fn top_apps(focus: &BTreeMap<String, u64>, limit: usize) -> Vec<(String, u64)> {
    let mut apps: Vec<(String, u64)> = Vec::new();
    for (app, seconds) in focus {
        if *seconds == 0 {
            continue;
        }
        let label = app_label(app);
        match apps.iter_mut().find(|(name, _)| name == &label) {
            Some((_, total)) => *total += seconds,
            None => apps.push((label, *seconds)),
        }
    }
    apps.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    apps.truncate(limit);
    apps
}

/// External plugins can extend the yearly deck with their own cards.
fn append_plugin_cards(slides: &mut Vec<Slide>, paths: &your_omarchy_core::Paths) {
    const MAX_CARDS: usize = 8;
    let mut added = 0;
    for provider in your_omarchy_core::plugins::provider_decks(paths) {
        for slide in provider.deck.slides {
            if added >= MAX_CARDS {
                return;
            }
            let kicker = slide
                .kicker
                .unwrap_or_else(|| format!("PLUGIN · {}", provider.name))
                .to_uppercase();
            let headline = if slide.headline.trim().is_empty() {
                provider.name.clone()
            } else {
                slide.headline
            };
            let rows = slide
                .rows
                .into_iter()
                .filter(|row| !row.label.is_empty() || !row.value.is_empty())
                .take(6)
                .map(|row| (row.label, row.value))
                .collect();
            slides.push(Slide::PluginCard {
                kicker,
                headline,
                caption: slide.caption.unwrap_or_default(),
                rows,
            });
            added += 1;
        }
    }
}

/// Weekly and monthly decks, read from the daily store. `year` keeps using `build`,
/// which can still reach all-time sources the store does not carry.
pub fn build_period(paths: &your_omarchy_core::Paths, period: Period, who: &str) -> Vec<Slide> {
    let store = Store::at(paths.your_omarchy_state());
    let summary = summary::load(&store, period);
    let previous = summary::load(&store, period.previous());
    let noun = period.noun();
    let mut slides = Vec::new();

    slides.push(Slide::PeriodCover {
        big: period.short(),
        label: period.label(),
        sub: format!("{}, here is your {noun}.", who),
    });

    if summary.focus_total >= 60 {
        let rows = summary
            .focus
            .iter()
            .filter(|(app, seconds)| *seconds >= 60 && !your_omarchy_core::text::is_self_app(app))
            .take(5)
            .map(|(app, seconds)| {
                let app = your_omarchy_core::icons::lookup(paths, app);
                (app.name, span_seconds(*seconds), app.icon)
            })
            .collect::<Vec<_>>();
        if !rows.is_empty() {
            let change = if previous.focus_total >= 60 {
                delta(summary.focus_total, previous.focus_total)
            } else {
                None
            };
            let caption = match change {
                Some(change) => format!(
                    "{} focused · {:+.0}% vs last {noun}.",
                    focus_label(summary.focus_total),
                    change
                ),
                None => format!(
                    "{} focused · the first {noun} with focus data.",
                    focus_label(summary.focus_total)
                ),
            };
            slides.push(Slide::Apps { rows, caption });
        }
    }

    if let Some(flow) = &summary.longest_flow {
        if flow.seconds >= 30 * 60 {
            slides.push(Slide::Count {
                value: flow.minutes(),
                unit: "minutes".into(),
                caption: format!(
                    "your longest unbroken flow this {noun}, mostly in {} on {}.",
                    app_label_with(paths, &flow.main_app),
                    month_day(flow.date)
                ),
                icon: your_omarchy_core::icons::lookup(paths, &flow.main_app).icon,
            });
        }
    }

    if !summary.workspaces.is_empty() {
        let rows = summary
            .workspaces
            .iter()
            .take(5)
            .map(|(workspace, seconds)| {
                let app = summary
                    .workspace_roles
                    .iter()
                    .find(|(name, _, _)| name == workspace)
                    .map(|(_, app, _)| app.clone())
                    .unwrap_or_default();
                let looked = if app.is_empty() {
                    None
                } else {
                    Some(your_omarchy_core::icons::lookup(paths, &app))
                };
                (
                    workspace_label(workspace),
                    span_seconds(*seconds),
                    looked
                        .as_ref()
                        .map(|app| app.name.clone())
                        .unwrap_or_default(),
                    looked.and_then(|app| app.icon),
                )
            })
            .collect();
        slides.push(Slide::Desks {
            headline: "Your workspaces".into(),
            caption: match summary.top_workspace.as_ref() {
                Some((workspace, seconds)) => format!(
                    "{} led with {} — where the {noun}'s time went, desk by desk.",
                    workspace_label(workspace),
                    span_seconds(*seconds)
                ),
                None => format!("Where the {noun}'s time went, desk by desk."),
            },
            rows,
        });
    }

    if summary.media_seconds >= 60 {
        let mut rows: Vec<(String, String)> = summary
            .media_artists
            .iter()
            .take(5)
            .map(|(artist, seconds)| (artist.clone(), span_seconds(*seconds)))
            .collect();
        if rows.is_empty() {
            rows = summary
                .media_titles
                .iter()
                .take(5)
                .map(|(title, seconds)| (title.clone(), span_seconds(*seconds)))
                .collect();
        }
        if !rows.is_empty() {
            slides.push(Slide::Rows {
                headline: "The soundtrack".into(),
                caption: format!(
                    "{} of music this {noun}.",
                    span_seconds(summary.media_seconds)
                ),
                rows,
            });
        }
    }

    if summary.screen_minutes > 0 {
        let weekly = period.kind == your_omarchy_core::period::Kind::Week;
        let columns = summary
            .days
            .iter()
            .map(|(date, day)| {
                let mut buckets = vec![0u32; 24];
                for (hour, minutes) in day.screen.iter().enumerate().take(24) {
                    buckets[hour] = *minutes;
                }
                let label = if weekly {
                    date.format("%a %-d").to_string()
                } else {
                    month_day(*date)
                };
                HeatmapDay {
                    label,
                    date: Some(*date),
                    buckets,
                    top_apps: top_apps(&day.focus, 4),
                    measured: true,
                }
            })
            .collect::<Vec<_>>();
        let max = columns
            .iter()
            .flat_map(|day| day.buckets.iter())
            .copied()
            .max()
            .unwrap_or(1)
            .max(1);
        slides.push(Slide::Heatmap {
            columns,
            max,
            total: span_minutes(summary.screen_minutes),
            span: period.label(),
            busiest: summary
                .busiest_day
                .map(|(date, seconds)| format!("{} · {}", month_day(date), span_seconds(seconds)))
                .unwrap_or_default(),
            title: format!("The shape of your {noun}"),
            days_as_rows: weekly,
            yearly: false,
        });
    }

    if summary.commits > 0 {
        slides.push(Slide::Count {
            value: summary.commits as u64,
            unit: "commits".into(),
            caption: format!("authored this {noun}."),
            icon: None,
        });
    }

    if summary.installs > 0 {
        let upgrades = if summary.upgrades > 0 {
            format!(" Plus {} upgrades.", thousands(summary.upgrades as u64))
        } else {
            String::new()
        };
        slides.push(Slide::Count {
            value: summary.installs as u64,
            unit: "packages".into(),
            caption: format!("installed this {noun}.{upgrades}"),
            icon: None,
        });
    }

    if !summary.plugins.is_empty() {
        slides.push(Slide::Rows {
            headline: format!(
                "{} new plugin{}",
                summary.plugins.len(),
                plural(summary.plugins.len())
            ),
            caption: format!("Added to Omarchy this {noun}."),
            rows: summary
                .plugins
                .iter()
                .map(|(date, name)| (name.clone(), month_day(*date)))
                .collect(),
        });
    }

    let has_content = slides.len() > 1;
    if has_content {
        slides.push(archetype_slide(summary.archetype()));
    }
    if !has_content {
        // A fresh install has an empty store by design; a long-running one with
        // an empty store needs the troubleshooting copy.
        if summary.focus_total < 30 * 60 && summary.screen_minutes < 30 {
            slides.push(gathering_signals());
        } else {
            slides.push(Slide::Empty {
                headline: "Nothing tracked yet".into(),
                body: format!(
                    "The store has no measured data for this {noun}. The tracker writes while you work; \
                     run `your-omarchy doctor` to see what is missing."
                ),
            });
        }
    }

    slides.push(Slide::Outro {
        headline: format!("That was your {noun}."),
        sub: format!(
            "{} of it measured, {} backfilled.",
            summary.measured_days,
            summary.days.len().saturating_sub(summary.measured_days)
        ),
        rows: vec![
            ("Focused time".into(), focus_label(summary.focus_total)),
            ("Screen time".into(), span_minutes(summary.screen_minutes)),
            (
                "Deepest flow".into(),
                summary
                    .longest_flow
                    .as_ref()
                    .map(|flow| span_seconds(flow.seconds))
                    .unwrap_or_else(|| "—".into()),
            ),
            ("Commits".into(), thousands(summary.commits as u64)),
            ("Packages".into(), thousands(summary.installs as u64)),
        ],
    });

    slides
}

/// Under a minute of focus reads as a dash, not "0m".
fn focus_label(seconds: u64) -> String {
    if seconds == 0 {
        "—".into()
    } else if seconds < 60 {
        "<1m".into()
    } else {
        span_seconds(seconds)
    }
}

fn plural(count: usize) -> &'static str {
    if count == 1 {
        ""
    } else {
        "s"
    }
}

/// The period that has the most to say right now: this week when it has any
/// substance, otherwise the current month.
pub fn best_period(paths: &your_omarchy_core::Paths) -> Period {
    let store = Store::at(paths.your_omarchy_state());
    let today = Local::now().date_naive();
    let week = Period::week_of(today);
    let summary = summary::load(&store, week);
    if summary.focus_total >= 60 || summary.days.len() >= 3 {
        week
    } else {
        Period::month_of(today)
    }
}

/// The most recent complete week that actually has data. Falls back to the
/// current week on a machine whose tracker just started.
pub fn latest_week_period(paths: &your_omarchy_core::Paths) -> Period {
    let store = Store::at(paths.your_omarchy_state());
    let today = Local::now().date_naive();
    let current = Period::week_of(today);
    let previous = current.previous();
    let summary = summary::load(&store, previous);
    if summary.days.is_empty() {
        current
    } else {
        previous
    }
}

/// "3 of 7 days measured" — the trust label the decks show in their footer.
pub fn period_badge(paths: &your_omarchy_core::Paths, period: Period) -> Option<String> {
    let store = Store::at(paths.your_omarchy_state());
    let summary = summary::load(&store, period);
    if summary.days.is_empty() {
        return None;
    }
    Some(format!(
        "{} of {} day{} measured",
        summary.measured_days,
        summary.days.len(),
        plural(summary.days.len())
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_titled_per_word_and_keep_short_numeric_suffixes() {
        assert_eq!(name_from("prathamesh913"), "Prathamesh");
        assert_eq!(name_from("dan2"), "Dan2");
        assert_eq!(name_from("user42"), "User42");
        assert_eq!(name_from("mary jane"), "Mary Jane");
        assert_eq!(name_from("o'connor"), "O'Connor");
        assert_eq!(name_from(""), "this machine");
        assert_eq!(source_name("Prathamesh913").as_deref(), Some("Prathamesh"));
    }

    #[test]
    fn compacts_token_counts() {
        assert_eq!(your_omarchy_core::text::compact(42), "42");
        assert_eq!(your_omarchy_core::text::compact(9_204), "9,204");
        assert_eq!(your_omarchy_core::text::compact(12_345), "12k");
        assert_eq!(your_omarchy_core::text::compact(9_204_311), "9.2M");
    }

    #[test]
    fn picks_the_week_when_the_store_has_focus_for_it() {
        let home = std::env::temp_dir().join(format!("your-omarchy-period-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let paths = your_omarchy_core::Paths::at(&home);
        let store = Store::at(paths.your_omarchy_state());
        store.ensure().unwrap();

        let today = Local::now().date_naive();
        store
            .update_day(today, |day| day.add_focus("zen", 600))
            .unwrap();

        assert_eq!(best_period(&paths), Period::week_of(today));
        assert_eq!(
            period_badge(&paths, Period::week_of(today)).as_deref(),
            Some("1 of 1 day measured")
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn latest_week_prefers_the_finished_week_with_data() {
        let home = std::env::temp_dir().join(format!("your-omarchy-latest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let paths = your_omarchy_core::Paths::at(&home);
        let store = Store::at(paths.your_omarchy_state());
        store.ensure().unwrap();

        let today = Local::now().date_naive();
        let previous = Period::week_of(today).previous();
        store
            .update_day(previous.start, |day| day.add_focus("zen", 600))
            .unwrap();

        assert_eq!(latest_week_period(&paths), previous);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn labels_window_classes() {
        assert_eq!(app_label("zen"), "Zen");
        assert_eq!(app_label("Alacritty"), "Alacritty");
        assert_eq!(app_label("com.t3tools.T3Code"), "T3tools T3 Code");
        assert_eq!(app_label("org.omarchy.terminal"), "Omarchy Terminal");
    }

    #[test]
    fn labels_workspaces() {
        assert_eq!(workspace_label("1"), "Workspace 1");
        assert_eq!(workspace_label("special"), "Special");
        assert_eq!(workspace_label(""), "Unnamed workspace");
    }

    #[test]
    fn terminal_caption_reads_the_top_command() {
        let clear = terminal_caption(&[("clear".into(), 412)]);
        assert!(clear.contains("412"));
        assert!(clear.contains("peace"));

        let git = terminal_caption(&[("git".into(), 97)]);
        assert!(git.contains("Trust issues"));

        let other = terminal_caption(&[("cargo".into(), 12)]);
        assert_eq!(other, "The ones you reached for without thinking.");
    }

    #[test]
    fn install_day_copy_scales_with_the_haul() {
        assert!(install_day_caption(3).contains("quiet"));
        assert!(install_day_caption(31).contains("moving truck"));
        assert!(install_day_caption(220).contains("AUR"));
    }

    #[test]
    fn screen_caption_calls_out_late_nights() {
        assert!(screen_caption(0.62, Some(3)).contains("Sleep is a package"));
        assert!(screen_caption(0.45, Some(20)).contains("missing person"));
        assert!(screen_caption(0.05, Some(19)).contains("early riser"));
    }

    #[test]
    fn fresh_machine_gets_a_gathering_signals_slide() {
        let home =
            std::env::temp_dir().join(format!("your-omarchy-cold-start-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let paths = your_omarchy_core::Paths::at(&home);

        let slides = build(&Wrapped::default(), &paths);
        let slide = slides
            .iter()
            .find(|slide| matches!(slide, Slide::GatheringSignals { .. }))
            .expect("a fresh machine should get a gathering-signals slide");
        assert_eq!(slide.kicker(), "GATHERING SIGNALS");

        let Slide::GatheringSignals { headline, rows, .. } = slide else {
            unreachable!()
        };
        assert_eq!(headline, "The journey has just begun");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].0, "Tracker status");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn yearly_deck_includes_the_archetype_slide() {
        let home = std::env::temp_dir().join(format!(
            "your-omarchy-archetype-slide-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&home);
        let paths = your_omarchy_core::Paths::at(&home);

        let slides = build(&Wrapped::default(), &paths);
        let archetype = slides
            .iter()
            .find_map(|slide| match slide {
                Slide::Archetype {
                    title,
                    criteria,
                    quote,
                    ..
                } => Some((title, criteria, quote)),
                _ => None,
            })
            .expect("yearly deck should carry an archetype");

        assert!(!archetype.0.is_empty());
        assert_eq!(archetype.1.len(), 3);
        assert!(!archetype.2.is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }
}

//! A period's numbers, read from the daily store. This is the boundary every recap
//! sits on: weekly, monthly and yearly decks all speak `PeriodSummary`.

use std::collections::BTreeMap;

use chrono::{Duration, NaiveDate};

use crate::period::Period;
use crate::store::{Day, FlowSession, Store, MEASURED};

#[derive(Debug, Clone, Default)]
pub struct PeriodSummary {
    pub period: Period,
    pub focus: Vec<(String, u64)>,
    pub focus_total: u64,
    pub workspaces: Vec<(String, u64)>,
    /// The workspace with the most dwell time in the period.
    pub top_workspace: Option<(String, u64)>,
    /// (workspace, app that owned it, seconds in that app).
    pub workspace_roles: Vec<(String, String, u64)>,
    pub screen_minutes: u32,
    pub screen_by_hour: [u32; 24],
    pub busiest_day: Option<(NaiveDate, u64)>,
    pub installs: u32,
    pub upgrades: u32,
    pub commits: u32,
    pub plugins: Vec<(NaiveDate, String)>,
    pub agents: Vec<(String, u64)>,
    /// Focus intervals merged into contiguous deep-work sessions.
    pub flow_sessions: Vec<FlowSession>,
    pub longest_flow: Option<FlowSession>,
    pub media_seconds: u64,
    pub media_artists: Vec<(String, u64)>,
    /// Player identity -> playback seconds.
    pub media_players: Vec<(String, u64)>,
    /// Clipboard entries observed while tracking, the only unbounded total.
    pub clipboard_copies: u32,
    pub media_titles: Vec<(String, u64)>,
    pub days: BTreeMap<NaiveDate, Day>,
    pub measured_days: usize,
}

impl PeriodSummary {
    /// Period decks have less to go on than the yearly one: focus, screen time,
    /// commits, installs and agents are enough to keep the archetype honest.
    pub fn archetype(&self) -> crate::archetype::ArchetypeProfile {
        crate::archetype::evaluate(&crate::archetype::Signals::from_summary(self))
    }
}

pub fn load(store: &Store, period: Period) -> PeriodSummary {
    let mut summary = PeriodSummary {
        period,
        measured_days: 0,
        ..Default::default()
    };

    for date in period.days() {
        let Some(day) = store.day(date) else {
            continue;
        };
        if day.sources.values().any(|source| source == MEASURED) {
            summary.measured_days += 1;
        }
        for (app, seconds) in &day.focus {
            summary.focus_total += seconds;
            match summary.focus.iter_mut().find(|(name, _)| name == app) {
                Some((_, total)) => *total += seconds,
                None => summary.focus.push((app.clone(), *seconds)),
            }
        }
        for (hour, minutes) in day.screen.iter().enumerate().take(24) {
            summary.screen_by_hour[hour] += minutes;
            summary.screen_minutes += minutes;
        }
        summary.installs += day.installs;
        summary.upgrades += day.upgrades;
        summary.commits += day.commits;
        for plugin in &day.plugins {
            summary.plugins.push((date, plugin.clone()));
        }
        for (agent, tokens) in &day.agents {
            match summary.agents.iter_mut().find(|(name, _)| name == agent) {
                Some((_, total)) => *total += tokens,
                None => summary.agents.push((agent.clone(), *tokens)),
            }
        }

        // Focus is the better activity signal; screen time is the fallback for days
        // that were only backfilled.
        let activity = if day.focus_seconds() > 0 {
            day.focus_seconds()
        } else {
            day.screen_minutes() as u64 * 60
        };
        if activity > 0
            && summary
                .busiest_day
                .map(|(_, best)| activity > best)
                .unwrap_or(true)
        {
            summary.busiest_day = Some((date, activity));
        }

        summary.days.insert(date, day);
    }

    let days: Vec<Day> = summary.days.values().cloned().collect();
    summary.workspaces = workspace_totals(&days);
    summary.top_workspace = summary.workspaces.first().cloned();
    summary.workspace_roles = workspace_roles(&days);
    summary.media_seconds = days.iter().map(|day| day.media_seconds).sum();
    summary.media_artists = media_artists(&days);
    summary.media_players = media_players(&days);
    summary.clipboard_copies = days.iter().map(|day| day.clipboard_copies).sum();
    summary.media_titles = media_titles(&days);
    summary.flow_sessions = daily_flows(&days);
    if summary.flow_sessions.is_empty() {
        summary.flow_sessions = store
            .flow_sessions()
            .into_iter()
            .filter(|session| period.contains(session.date))
            .collect();
    }
    summary.longest_flow = summary
        .flow_sessions
        .iter()
        .cloned()
        .max_by_key(|session| session.seconds);

    summary
        .focus
        .sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    summary.agents.sort_by_key(|a| std::cmp::Reverse(a.1));
    summary.plugins.sort();
    summary
}

/// Workspace dwell time across a set of days, biggest first.
pub fn workspace_totals(days: &[Day]) -> Vec<(String, u64)> {
    let mut totals: BTreeMap<String, u64> = BTreeMap::new();
    for day in days {
        for (workspace, seconds) in &day.workspaces {
            *totals.entry(workspace.clone()).or_default() += seconds;
        }
    }
    let mut totals: Vec<(String, u64)> = totals.into_iter().collect();
    totals.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    totals
}

/// The app that earned each workspace its keep: (workspace, app, seconds).
pub fn workspace_roles(days: &[Day]) -> Vec<(String, String, u64)> {
    let mut apps: BTreeMap<String, BTreeMap<String, u64>> = BTreeMap::new();
    for day in days {
        for (workspace, focused) in &day.workspace_focus {
            let entry = apps.entry(workspace.clone()).or_default();
            for (app, seconds) in focused {
                if crate::text::is_self_app(app) {
                    continue;
                }
                *entry.entry(app.clone()).or_default() += seconds;
            }
        }
    }

    let mut roles: Vec<(String, String, u64)> = apps
        .into_iter()
        .filter_map(|(workspace, focused)| {
            let mut focused: Vec<(String, u64)> = focused.into_iter().collect();
            focused.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            focused
                .first()
                .map(|(app, seconds)| (workspace, app.clone(), *seconds))
        })
        .collect();
    roles.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
    roles
}

pub fn media_artists(days: &[Day]) -> Vec<(String, u64)> {
    let mut artists: BTreeMap<String, u64> = BTreeMap::new();
    for day in days {
        for (artist, seconds) in &day.media_artists {
            *artists.entry(artist.clone()).or_default() += seconds;
        }
    }
    let mut artists: Vec<(String, u64)> = artists.into_iter().collect();
    artists.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    artists
}

/// Focus seconds per app, accumulated from the permanent daily rollups.
pub fn focus_apps(days: &[Day]) -> Vec<(String, u64)> {
    let mut apps: BTreeMap<String, u64> = BTreeMap::new();
    for day in days {
        for (app, seconds) in &day.focus {
            *apps.entry(app.clone()).or_default() += seconds;
        }
    }
    let mut apps: Vec<(String, u64)> = apps.into_iter().collect();
    apps.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    apps
}

/// The longest session recorded on each day, as stored in the rollup.
pub fn daily_flows(days: &[Day]) -> Vec<FlowSession> {
    days.iter()
        .filter_map(|day| {
            let start = day.longest_flow_start?;
            if day.longest_flow_seconds == 0 {
                return None;
            }
            Some(FlowSession {
                date: day.date,
                start,
                end: start + Duration::seconds(day.longest_flow_seconds as i64),
                seconds: day.longest_flow_seconds,
                main_app: day.longest_flow_app.clone(),
            })
        })
        .collect()
}

pub fn longest_flow(days: &[Day]) -> Option<FlowSession> {
    daily_flows(days)
        .into_iter()
        .max_by_key(|session| session.seconds)
}

pub fn media_players(days: &[Day]) -> Vec<(String, u64)> {
    let mut players: BTreeMap<String, u64> = BTreeMap::new();
    for day in days {
        for (player, seconds) in &day.media_players {
            *players.entry(player.clone()).or_default() += seconds;
        }
    }
    let mut players: Vec<(String, u64)> = players.into_iter().collect();
    players.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    players
}

pub fn media_titles(days: &[Day]) -> Vec<(String, u64)> {
    let mut titles: BTreeMap<String, u64> = BTreeMap::new();
    for day in days {
        for (title, seconds) in &day.media_titles {
            *titles.entry(title.clone()).or_default() += seconds;
        }
    }
    let mut titles: Vec<(String, u64)> = titles.into_iter().collect();
    titles.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    titles
}

/// Percent change, or `None` when the previous period has nothing to compare with.
pub fn delta(current: u64, previous: u64) -> Option<f32> {
    if previous == 0 || current == 0 {
        return None;
    }
    Some((current as f32 - previous as f32) / previous as f32 * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Event, Store};
    use chrono::{NaiveDate, TimeZone};

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn store_with_days(name: &str) -> Store {
        let root = std::env::temp_dir().join(format!(
            "your-omarchy-summary-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let store = Store::at(root);
        store.ensure().unwrap();
        store
    }

    #[test]
    fn adds_up_a_week() {
        let store = store_with_days("week");
        for (day, app, seconds, screen, commits) in [
            (date(2026, 11, 16), "zen", 3600u64, 120u32, 3u32),
            (date(2026, 11, 17), "zen", 1800, 60, 0),
            (date(2026, 11, 17), "alacritty", 900, 0, 2),
        ] {
            store
                .update_day(day, |entry| {
                    entry.add_focus(app, seconds);
                    entry.add_screen(10, screen as u64);
                    entry.commits += commits;
                })
                .unwrap();
        }

        let summary = load(&store, Period::week_of(date(2026, 11, 18)));
        assert_eq!(summary.focus_total, 6300);
        assert_eq!(summary.focus[0], ("zen".to_string(), 5400));
        assert_eq!(summary.commits, 5);
        assert_eq!(summary.busiest_day.unwrap().0, date(2026, 11, 16));
        assert_eq!(summary.screen_by_hour[10], 3);

        let previous = load(&store, Period::week_of(date(2026, 11, 9)));
        assert_eq!(previous.focus_total, 0);
        assert_eq!(delta(summary.focus_total, previous.focus_total), None);
        assert_eq!(delta(200, 100), Some(100.0));
        assert_eq!(delta(50, 100), Some(-50.0));

        let _ = std::fs::remove_dir_all(store.root());
    }

    #[test]
    fn reports_workspace_roles_and_media() {
        let store = store_with_days("roles");
        let day = date(2026, 11, 17);
        store
            .update_day(day, |entry| {
                entry.add_workspace("1", 3600);
                entry.add_workspace("2", 1800);
                entry.add_workspace_focus("1", "alacritty", 2400);
                entry.add_workspace_focus("1", "zen", 1200);
                entry.add_workspace_focus("2", "zen", 1800);
                entry.add_media("Bonobo", "Kerala", 300);
            })
            .unwrap();

        let summary = load(&store, Period::week_of(day));
        assert_eq!(summary.top_workspace, Some(("1".into(), 3600)));
        assert_eq!(
            summary.workspace_roles[0],
            ("1".to_string(), "alacritty".to_string(), 2400)
        );
        assert_eq!(summary.media_seconds, 300);
        assert_eq!(summary.media_artists[0], ("Bonobo".to_string(), 300));
        let _ = std::fs::remove_dir_all(store.root());
    }

    #[test]
    fn finds_flow_sessions_within_a_period() {
        let store = store_with_days("flow");
        let tz = chrono::FixedOffset::east_opt(5 * 3600 + 1800).unwrap();
        let at = |hour, minute| tz.with_ymd_and_hms(2026, 11, 17, hour, minute, 0).unwrap();
        for (start, end, app) in [
            (at(9, 0), at(9, 40), "zen"),
            (at(9, 50), at(10, 30), "alacritty"),
        ] {
            store
                .append_event(&Event {
                    kind: "focus".into(),
                    start,
                    end,
                    name: app.into(),
                    title: String::new(),
                })
                .unwrap();
        }

        let summary = load(&store, Period::week_of(date(2026, 11, 17)));
        assert_eq!(summary.flow_sessions.len(), 1);
        assert_eq!(summary.longest_flow.unwrap().seconds, 90 * 60);
        let _ = std::fs::remove_dir_all(store.root());
    }

    #[test]
    fn workspace_roles_ignore_the_recap_itself() {
        let date = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();
        let mut day = crate::store::Day::new(date);
        day.workspace_focus.insert(
            "5".into(),
            [
                ("your-omarchy".to_string(), 600u64),
                ("zen".to_string(), 120),
            ]
            .into_iter()
            .collect(),
        );

        let roles = workspace_roles(&[day]);
        assert_eq!(roles[0].0, "5");
        assert_eq!(roles[0].1, "zen");
    }

    #[test]
    fn clipboard_copies_and_players_add_up() {
        let date = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();
        let mut first = crate::store::Day::new(date);
        first.clipboard_copies = 12;
        first.media_players.insert("Spotify".into(), 90);
        let mut second = crate::store::Day::new(date);
        second.clipboard_copies = 5;
        second.media_players.insert("Spotify".into(), 30);
        second.media_players.insert("mpv".into(), 10);

        let players = media_players(&[first.clone(), second.clone()]);
        assert_eq!(players[0], ("Spotify".to_string(), 120));
        assert_eq!(players[1], ("mpv".to_string(), 10));
        assert_eq!(first.clipboard_copies + second.clipboard_copies, 17);
    }

    #[test]
    fn daily_rollups_carry_apps_and_flows_without_events() {
        use chrono::{Local, TimeZone};

        let date = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();
        let mut day = Day::new(date);
        day.add_focus("zen", 3600);
        day.add_focus("alacritty", 900);
        let start = Local
            .with_ymd_and_hms(2026, 11, 22, 9, 0, 0)
            .unwrap()
            .fixed_offset();
        day.longest_flow_start = Some(start);
        day.longest_flow_seconds = 75 * 60;
        day.longest_flow_app = "zen".into();

        assert_eq!(focus_apps(&[day.clone()])[0], ("zen".to_string(), 3600));
        let flow = longest_flow(&[day]).unwrap();
        assert_eq!(flow.main_app, "zen");
        assert_eq!(flow.minutes(), 75);
        assert_eq!(flow.date, date);
    }

    #[test]
    fn missing_days_are_simply_absent() {
        let store = store_with_days("empty");
        let summary = load(&store, Period::month_of(date(2026, 11, 1)));
        assert_eq!(summary.focus_total, 0);
        assert!(summary.days.is_empty());
        assert!(summary.busiest_day.is_none());
        let _ = std::fs::remove_dir_all(store.root());
    }
}

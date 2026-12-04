//! The store behind every recap: one JSON file per day, kept forever, plus a
//! short-lived raw event log. Weekly and monthly recaps are only possible because
//! the daily files outlive the sources they were built from.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use chrono::{DateTime, FixedOffset, Local, NaiveDate};
use serde::{Deserialize, Serialize};

pub const SCHEMA: u32 = 1;

/// Two focus intervals closer together than this still belong to one flow
/// session. A lunch break should end a session; a glance at a notification
/// should not.
pub const FLOW_GAP_MINUTES: i64 = 30;
/// Anything shorter than this is a burst, not deep work.
pub const FLOW_MIN_MINUTES: u64 = 5;

/// How a number got here. Surfaced in the UI so a backfilled guess never looks
/// like a measurement.
pub const MEASURED: &str = "measured";
pub const BACKFILLED: &str = "backfilled";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Day {
    pub date: NaiveDate,
    /// Window class -> focused seconds.
    #[serde(default)]
    pub focus: BTreeMap<String, u64>,
    /// Workspace name -> seconds.
    #[serde(default)]
    pub workspaces: BTreeMap<String, u64>,
    /// Workspace name -> window class -> focused seconds while that workspace
    /// was active. This is the "role" a workspace served that day.
    #[serde(default)]
    pub workspace_focus: BTreeMap<String, BTreeMap<String, u64>>,
    /// Seconds of music playback reported by MPRIS.
    #[serde(default)]
    pub media_seconds: u64,
    /// MPRIS player identity -> playback seconds.
    #[serde(default)]
    pub media_players: BTreeMap<String, u64>,
    /// Clipboard entries that appeared while the tracker was running. The
    /// history file caps at 500, so this is the only real total we can keep.
    #[serde(default)]
    pub clipboard_copies: u32,
    /// Longest unbroken focus session on this day. Kept in the daily rollup so
    /// the yearly deck does not lose it when raw events are pruned.
    #[serde(default)]
    pub longest_flow_seconds: u64,
    #[serde(default)]
    pub longest_flow_app: String,
    #[serde(default)]
    pub longest_flow_start: Option<chrono::DateTime<chrono::FixedOffset>>,
    /// Artist -> playback seconds.
    #[serde(default)]
    pub media_artists: BTreeMap<String, u64>,
    /// Track title -> playback seconds.
    #[serde(default)]
    pub media_titles: BTreeMap<String, u64>,
    /// Minutes of screen-on time per hour, 24 entries.
    #[serde(default)]
    pub screen: Vec<u32>,
    #[serde(default)]
    pub installs: u32,
    #[serde(default)]
    pub upgrades: u32,
    #[serde(default)]
    pub commits: u32,
    #[serde(default)]
    pub plugins: Vec<String>,
    #[serde(default)]
    pub clipboard_items: u32,
    #[serde(default)]
    pub clipboard_images: u32,
    /// Agent id -> tokens.
    #[serde(default)]
    pub agents: BTreeMap<String, u64>,
    /// Field -> measured|backfilled.
    #[serde(default)]
    pub sources: BTreeMap<String, String>,
}

impl Day {
    pub fn new(date: NaiveDate) -> Self {
        Self {
            date,
            screen: vec![0; 24],
            ..Default::default()
        }
    }

    pub fn focus_seconds(&self) -> u64 {
        self.focus.values().sum()
    }

    pub fn screen_minutes(&self) -> u32 {
        self.screen.iter().sum()
    }

    pub fn add_focus(&mut self, app: &str, seconds: u64) {
        if app.is_empty() || seconds == 0 {
            return;
        }
        *self.focus.entry(app.to_string()).or_default() += seconds;
        self.sources.insert("focus".into(), MEASURED.into());
    }

    pub fn add_workspace(&mut self, name: &str, seconds: u64) {
        if name.is_empty() || seconds == 0 {
            return;
        }
        *self.workspaces.entry(name.to_string()).or_default() += seconds;
        self.sources.insert("workspaces".into(), MEASURED.into());
    }

    /// Records what a workspace was actually used for: the focused app while it
    /// was the active workspace.
    pub fn add_workspace_focus(&mut self, workspace: &str, app: &str, seconds: u64) {
        if workspace.is_empty() || app.is_empty() || seconds == 0 {
            return;
        }
        *self
            .workspace_focus
            .entry(workspace.to_string())
            .or_default()
            .entry(app.to_string())
            .or_default() += seconds;
        self.sources
            .insert("workspace_focus".into(), MEASURED.into());
    }

    pub fn add_media(&mut self, artist: &str, title: &str, seconds: u64) {
        if seconds == 0 {
            return;
        }
        self.media_seconds += seconds;
        if !artist.is_empty() {
            *self.media_artists.entry(artist.to_string()).or_default() += seconds;
        }
        if !title.is_empty() {
            *self.media_titles.entry(title.to_string()).or_default() += seconds;
        }
        self.sources.insert("media".into(), MEASURED.into());
    }

    pub fn add_screen(&mut self, hour: u8, seconds: u64) {
        if (hour as usize) >= 24 || seconds == 0 {
            return;
        }
        if self.screen.len() < 24 {
            self.screen.resize(24, 0);
        }
        self.screen[hour as usize] += (seconds / 60).max(1) as u32;
        self.sources.insert("screen".into(), MEASURED.into());
    }

    /// Fills a field only when it is still empty, so measured data always wins
    /// over a backfill pass.
    pub fn fill_from(&mut self, other: &Day) {
        if self.focus.is_empty() && !other.focus.is_empty() {
            self.focus = other.focus.clone();
            self.sources.insert("focus".into(), BACKFILLED.into());
        }
        if self.screen_minutes() == 0 && other.screen_minutes() > 0 {
            self.screen = other.screen.clone();
            self.sources.insert("screen".into(), BACKFILLED.into());
        }
        if self.installs == 0 && other.installs > 0 {
            self.installs = other.installs;
            self.sources.insert("installs".into(), BACKFILLED.into());
        }
        if self.upgrades == 0 && other.upgrades > 0 {
            self.upgrades = other.upgrades;
            self.sources.insert("upgrades".into(), BACKFILLED.into());
        }
        if self.commits == 0 && other.commits > 0 {
            self.commits = other.commits;
            self.sources.insert("commits".into(), BACKFILLED.into());
        }
        if self.plugins.is_empty() && !other.plugins.is_empty() {
            self.plugins = other.plugins.clone();
            self.sources.insert("plugins".into(), BACKFILLED.into());
        }
        if self.agents.is_empty() && !other.agents.is_empty() {
            self.agents = other.agents.clone();
            self.sources.insert("agents".into(), BACKFILLED.into());
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Event {
    pub kind: String,
    pub start: chrono::DateTime<chrono::FixedOffset>,
    pub end: chrono::DateTime<chrono::FixedOffset>,
    pub name: String,
    #[serde(default)]
    pub title: String,
}

impl Event {
    pub fn seconds(&self) -> i64 {
        (self.end - self.start).num_seconds()
    }
}

/// A contiguous stretch of focus. Focus intervals join a session when the gap
/// between them is under [`FLOW_GAP_MINUTES`]; the session lasts from the first
/// interval's start to the last interval's end.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FlowSession {
    /// Date the session started, in the offset the tracker recorded.
    pub date: NaiveDate,
    pub start: DateTime<FixedOffset>,
    pub end: DateTime<FixedOffset>,
    pub seconds: u64,
    /// The app that held focus the longest during the session.
    pub main_app: String,
}

impl FlowSession {
    pub fn minutes(&self) -> u64 {
        self.seconds / 60
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    /// Name shown on the cover. Empty means "resolve from the account/git".
    pub name: String,
    /// Window titles are off by default: they leak URLs and file names.
    pub store_titles: bool,
    /// A desktop notification when the previous week's recap is ready.
    pub weekly_notice: bool,
    pub retention_days: u32,
    /// Animate slides and the ambient aurora. Off for reduced motion.
    pub animate: bool,
    /// Extra directories to scan for git repositories, on top of the defaults.
    pub project_dirs: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            name: String::new(),
            store_titles: false,
            weekly_notice: true,
            retention_days: 90,
            animate: true,
            project_dirs: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn discover() -> Self {
        Self::at(crate::Paths::discover().your_omarchy_state())
    }

    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn daily_dir(&self) -> PathBuf {
        self.root.join("daily")
    }

    pub fn events_path(&self) -> PathBuf {
        self.root.join("events.jsonl")
    }

    pub fn meta_path(&self) -> PathBuf {
        self.root.join("meta.json")
    }

    pub fn ensure(&self) -> io::Result<()> {
        std::fs::create_dir_all(self.daily_dir())?;
        if !self.meta_path().exists() {
            let meta = serde_json::json!({
                "schema": SCHEMA,
                "created_at": Local::now().to_rfc3339(),
            });
            write_atomic(
                &self.meta_path(),
                serde_json::to_string_pretty(&meta)?.as_bytes(),
            )?;
        }
        self.migrate_legacy()?;
        Ok(())
    }

    /// Whether first-run setup has been completed (or deliberately skipped).
    pub fn onboarded(&self) -> bool {
        let Ok(raw) = std::fs::read_to_string(self.meta_path()) else {
            return false;
        };
        serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .and_then(|meta| meta.get("onboarded").and_then(|value| value.as_bool()))
            .unwrap_or(false)
    }

    pub fn set_onboarded(&self, value: bool) -> io::Result<()> {
        let mut meta = std::fs::read_to_string(self.meta_path())
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .unwrap_or_else(|| {
                serde_json::json!({
                    "schema": SCHEMA,
                    "created_at": Local::now().to_rfc3339(),
                })
            });
        meta["onboarded"] = serde_json::Value::Bool(value);
        write_atomic(
            &self.meta_path(),
            serde_json::to_string_pretty(&meta)?.as_bytes(),
        )
    }

    pub fn day_path(&self, date: NaiveDate) -> PathBuf {
        self.daily_dir()
            .join(format!("{}.json", date.format("%Y-%m-%d")))
    }

    pub fn day(&self, date: NaiveDate) -> Option<Day> {
        let raw = std::fs::read_to_string(self.day_path(date)).ok()?;
        let mut day: Day = serde_json::from_str(&raw).ok()?;
        if day.screen.len() < 24 {
            day.screen.resize(24, 0);
        }
        Some(day)
    }

    pub fn save_day(&self, day: &Day) -> io::Result<()> {
        std::fs::create_dir_all(self.daily_dir())?;
        let raw = serde_json::to_string_pretty(day).map_err(io::Error::other)?;
        write_atomic(&self.day_path(day.date), raw.as_bytes())
    }

    /// Read, change, write. Creates the day when missing.
    pub fn update_day(&self, date: NaiveDate, change: impl FnOnce(&mut Day)) -> io::Result<Day> {
        let mut day = self.day(date).unwrap_or_else(|| Day::new(date));
        change(&mut day);
        self.save_day(&day)?;
        Ok(day)
    }

    pub fn dates(&self) -> Vec<NaiveDate> {
        let Ok(entries) = std::fs::read_dir(self.daily_dir()) else {
            return Vec::new();
        };
        let mut dates: Vec<NaiveDate> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().to_string();
                NaiveDate::parse_from_str(name.trim_end_matches(".json"), "%Y-%m-%d").ok()
            })
            .collect();
        dates.sort();
        dates
    }

    pub fn days(&self) -> Vec<Day> {
        self.dates()
            .into_iter()
            .filter_map(|date| self.day(date))
            .collect()
    }

    pub fn append_event(&self, event: &Event) -> io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        let Ok(line) = serde_json::to_string(event) else {
            return Ok(());
        };
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.events_path())?;
        writeln!(file, "{line}")
    }

    pub fn events(&self) -> Vec<Event> {
        let Ok(raw) = std::fs::read_to_string(self.events_path()) else {
            return Vec::new();
        };
        raw.lines()
            .filter_map(|line| serde_json::from_str::<Event>(line.trim()).ok())
            .collect()
    }

    /// Merges focus intervals into flow sessions. Sessions shorter than five
    /// minutes are dropped: they are bursts, not deep work.
    pub fn flow_sessions(&self) -> Vec<FlowSession> {
        let mut events: Vec<Event> = self
            .events()
            .into_iter()
            .filter(|event| event.kind == "focus" && event.seconds() >= 2 && !event.name.is_empty())
            .collect();
        events.sort_by_key(|a| a.start);

        let mut sessions = Vec::new();
        let mut current: Option<FlowBuilder> = None;

        for event in events {
            let seconds = event.seconds() as u64;
            match current.as_mut() {
                Some(flow) if (event.start - flow.end).num_minutes() < FLOW_GAP_MINUTES => {
                    if event.end > flow.end {
                        flow.end = event.end;
                    }
                    *flow.apps.entry(event.name).or_default() += seconds;
                }
                _ => {
                    if let Some(flow) = current.take() {
                        if let Some(session) = flow.finish() {
                            sessions.push(session);
                        }
                    }
                    let mut apps = BTreeMap::new();
                    apps.insert(event.name, seconds);
                    current = Some(FlowBuilder {
                        start: event.start,
                        end: event.end,
                        apps,
                    });
                }
            }
        }

        if let Some(flow) = current.take() {
            if let Some(session) = flow.finish() {
                sessions.push(session);
            }
        }
        sessions
    }

    /// The single longest stretch of unbroken focus in the store.
    pub fn longest_flow(&self) -> Option<FlowSession> {
        self.flow_sessions()
            .into_iter()
            .max_by_key(|session| session.seconds)
    }

    /// Raw events are only needed for recomputing recent days.
    pub fn prune_events(&self, retention_days: u32) -> io::Result<usize> {
        let Ok(raw) = std::fs::read_to_string(self.events_path()) else {
            return Ok(0);
        };
        let cutoff = Local::now().date_naive() - chrono::Duration::days(retention_days as i64);
        let kept: Vec<&str> = raw
            .lines()
            .filter(|line| {
                serde_json::from_str::<Event>(line.trim())
                    .map(|event| event.start.with_timezone(&Local).date_naive() >= cutoff)
                    .unwrap_or(false)
            })
            .collect();
        let removed = raw.lines().count().saturating_sub(kept.len());
        write_atomic(
            &self.events_path(),
            format!("{}\n", kept.join("\n")).as_bytes(),
        )?;
        Ok(removed)
    }

    fn migrate_legacy(&self) -> io::Result<()> {
        if self.events_path().exists() {
            return Ok(());
        }
        let legacy = crate::Paths::discover()
            .home
            .join(".local/state/omarchy-wrapped/focus.jsonl");
        let Ok(raw) = std::fs::read_to_string(&legacy) else {
            return Ok(());
        };
        let mut out = String::new();
        for line in raw.lines() {
            let Ok(event) = serde_json::from_str::<Event>(line.trim()) else {
                continue;
            };
            if let Ok(text) = serde_json::to_string(&event) {
                out.push_str(&text);
                out.push('\n');
            }
        }
        write_atomic(&self.events_path(), out.as_bytes())?;
        let _ = std::fs::rename(&legacy, legacy.with_extension("jsonl.migrated"));
        Ok(())
    }
}

struct FlowBuilder {
    start: DateTime<FixedOffset>,
    end: DateTime<FixedOffset>,
    apps: BTreeMap<String, u64>,
}

impl FlowBuilder {
    fn finish(self) -> Option<FlowSession> {
        let seconds = (self.end - self.start).num_seconds();
        if seconds < (FLOW_MIN_MINUTES * 60) as i64 {
            return None;
        }
        let mut apps: Vec<(String, u64)> = self.apps.into_iter().collect();
        apps.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        Some(FlowSession {
            date: self.start.date_naive(),
            start: self.start,
            end: self.end,
            seconds: seconds as u64,
            main_app: apps.first().map(|(app, _)| app.clone()).unwrap_or_default(),
        })
    }
}

pub fn save_config(path: &Path, config: &Config) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let name = config.name.replace('\\', "\\\\").replace('"', "\\\"");
    let text = format!(
        "# Name shown on the cover. Empty uses your account name, then git, then $USER.\n\
         name = \"{}\"\n\
         # Window titles can contain URLs and file names, so they are off by default.\n\
         store_titles = {}\n\
         # Monday morning nudge when last week's recap is ready.\n\
         weekly_notice = {}\n\
         # Raw events are pruned after this many days; daily rollups are kept forever.\n\
         retention_days = {}\n\
         # Extra git roots beyond ~/Projects, ~/dev, ~/src and friends, comma separated.\n\
         project_dirs = \"{}\"\n",
        name,
        config.store_titles,
        config.weekly_notice,
        config.retention_days,
        config.project_dirs.join(", ")
    );
    write_atomic(path, text.as_bytes())
}

pub fn load_config(path: &Path) -> Config {
    let mut config = Config::default();
    let Ok(raw) = std::fs::read_to_string(path) else {
        return config;
    };
    for line in raw.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        match key.trim() {
            "name" => config.name = value.trim().to_string(),
            "store_titles" => config.store_titles = value == "true",
            "weekly_notice" => config.weekly_notice = value == "true",
            "retention_days" => {
                if let Ok(days) = value.parse::<u32>() {
                    config.retention_days = days.max(1);
                }
            }
            "animate" => config.animate = value == "true",
            "project_dirs" => config.project_dirs = parse_project_dirs(value),
            _ => {}
        }
    }
    config
}

/// Accepts `["~/dev", "~/src"]` or a plain comma-separated list.
fn parse_project_dirs(value: &str) -> Vec<String> {
    value
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|part| {
            part.trim()
                .trim_matches('"')
                .trim_matches('\'')
                .trim()
                .to_string()
        })
        .filter(|part| !part.is_empty())
        .collect()
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension(format!(
        "{}.tmp",
        path.extension().and_then(|e| e.to_str()).unwrap_or("")
    ));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn temp_store(name: &str) -> Store {
        let root =
            std::env::temp_dir().join(format!("your-omarchy-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = Store::at(root);
        store.ensure().unwrap();
        store
    }

    #[test]
    fn round_trips_a_day() {
        let store = temp_store("roundtrip");
        let date = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();
        store
            .update_day(date, |day| {
                day.add_focus("zen", 3600);
                day.add_screen(21, 1800);
                day.installs = 12;
            })
            .unwrap();

        let day = store.day(date).unwrap();
        assert_eq!(day.focus["zen"], 3600);
        assert_eq!(day.screen_minutes(), 30);
        assert!(store.dates().contains(&date));
        let _ = std::fs::remove_dir_all(store.root());
    }

    #[test]
    fn backfill_never_overwrites_measured_values() {
        let date = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();
        let mut measured = Day::new(date);
        measured.add_focus("zen", 60);

        let mut guess = Day::new(date);
        guess.add_focus("zen", 9999);
        guess.installs = 3;

        measured.fill_from(&guess);
        assert_eq!(measured.focus["zen"], 60);
        assert_eq!(measured.installs, 3);
        assert_eq!(measured.sources["installs"], BACKFILLED);
    }

    #[test]
    fn onboarding_flag_round_trips() {
        let store = temp_store("onboarded");
        assert!(!store.onboarded());
        store.set_onboarded(true).unwrap();
        assert!(store.onboarded());
        let _ = std::fs::remove_dir_all(store.root());
    }

    #[test]
    fn saves_config_that_loads_back() {
        let path =
            std::env::temp_dir().join(format!("your-omarchy-save-{}.toml", std::process::id()));
        let config = Config {
            name: "Prathamesh Jadhav".into(),
            store_titles: true,
            weekly_notice: false,
            retention_days: 14,
            animate: false,
            project_dirs: vec!["~/dev".into(), "~/src".into()],
        };
        save_config(&path, &config).unwrap();
        let loaded = load_config(&path);
        assert_eq!(loaded.name, "Prathamesh Jadhav");
        assert!(loaded.store_titles);
        assert!(!loaded.weekly_notice);
        assert_eq!(loaded.retention_days, 14);
        assert_eq!(loaded.project_dirs, vec!["~/dev", "~/src"]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn parses_config_and_ignores_junk() {
        let path =
            std::env::temp_dir().join(format!("your-omarchy-cfg-{}.toml", std::process::id()));
        std::fs::write(
            &path,
            "store_titles = true\nretention_days = 30 # keep a month\nnonsense\n",
        )
        .unwrap();
        let config = load_config(&path);
        assert!(config.store_titles);
        assert_eq!(config.retention_days, 30);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn reads_project_dirs_in_both_shapes() {
        assert_eq!(
            parse_project_dirs(r#"["~/dev", "~/src"]"#),
            vec!["~/dev", "~/src"]
        );
        assert_eq!(
            parse_project_dirs("~/code, /srv/git"),
            vec!["~/code", "/srv/git"]
        );
        assert!(parse_project_dirs("").is_empty());
        assert!(parse_project_dirs("[]").is_empty());
    }

    #[test]
    fn prunes_old_events_only() {
        let store = temp_store("prune");
        let now = Local::now();
        let old = now - chrono::Duration::days(200);
        for (start, end) in [
            (old, old + chrono::Duration::seconds(5)),
            (now, now + chrono::Duration::seconds(5)),
        ] {
            store
                .append_event(&Event {
                    kind: "focus".into(),
                    start: start.fixed_offset(),
                    end: end.fixed_offset(),
                    name: "zen".into(),
                    title: String::new(),
                })
                .unwrap();
        }
        assert_eq!(store.prune_events(90).unwrap(), 1);
        assert_eq!(store.events().len(), 1);
        let _ = std::fs::remove_dir_all(store.root());
    }

    #[test]
    fn groups_focus_into_flow_sessions() {
        let store = temp_store("flow");
        let tz = chrono::FixedOffset::east_opt(5 * 3600 + 1800).unwrap();
        let at = |hour, minute| tz.with_ymd_and_hms(2026, 11, 22, hour, minute, 0).unwrap();
        for (start, end, app) in [
            (at(10, 0), at(10, 30), "zen"),
            (at(10, 45), at(11, 15), "alacritty"),
            (at(12, 0), at(12, 10), "zen"),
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

        let sessions = store.flow_sessions();
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].seconds, 75 * 60);
        assert_eq!(
            sessions[0].date,
            NaiveDate::from_ymd_opt(2026, 11, 22).unwrap()
        );
        assert_eq!(sessions[1].seconds, 10 * 60);
        assert_eq!(store.longest_flow().unwrap().seconds, 75 * 60);
        let _ = std::fs::remove_dir_all(store.root());
    }

    #[test]
    fn workspace_roles_are_derived_from_focus() {
        let date = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();
        let mut day = Day::new(date);
        day.add_workspace_focus("1", "zen", 600);
        day.add_workspace_focus("1", "alacritty", 1200);
        day.add_workspace_focus("2", "zen", 300);
        assert_eq!(day.workspace_focus["1"]["alacritty"], 1200);
        assert_eq!(day.sources["workspace_focus"], MEASURED);
    }

    #[test]
    fn media_rolls_up_into_a_day() {
        let date = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();
        let mut day = Day::new(date);
        day.add_media("Bonobo", "Kerala", 180);
        day.add_media("Bonobo", "Migration", 120);
        assert_eq!(day.media_seconds, 300);
        assert_eq!(day.media_artists["Bonobo"], 300);
        assert_eq!(day.media_titles.len(), 2);
        assert_eq!(day.sources["media"], MEASURED);
    }

    #[test]
    fn screen_hours_stay_within_a_day() {
        let date = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();
        let mut day = Day::new(date);
        day.add_screen(23, 120);
        day.add_screen(40, 120);
        assert_eq!(day.screen[23], 2);
        assert_eq!(day.screen.len(), 24);
        assert_eq!(day.screen_minutes(), 2);
    }

    #[test]
    fn timestamp_helpers_are_stable() {
        let stamp = Local.with_ymd_and_hms(2026, 11, 22, 9, 0, 0).unwrap();
        assert_eq!(stamp.format("%H").to_string(), "09");
    }
}

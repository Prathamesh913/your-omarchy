//! The store behind every recap: one JSON file per day, kept forever, plus a
//! short-lived raw event log. Weekly and monthly recaps are only possible because
//! the daily files outlive the sources they were built from.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize};

pub const SCHEMA: u32 = 1;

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

#[derive(Debug, Clone, Copy)]
pub struct Config {
    /// Window titles are off by default: they leak URLs and file names.
    pub store_titles: bool,
    /// A desktop notification when the previous week's recap is ready.
    pub weekly_notice: bool,
    pub retention_days: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            store_titles: false,
            weekly_notice: true,
            retention_days: 90,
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

pub fn save_config(path: &Path, config: &Config) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = format!(
        "# Window titles can contain URLs and file names, so they are off by default.\n\
         store_titles = {}\n\
         # Monday morning nudge when last week's recap is ready.\n\
         weekly_notice = {}\n\
         # Raw events are pruned after this many days; daily rollups are kept forever.\n\
         retention_days = {}\n",
        config.store_titles, config.weekly_notice, config.retention_days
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
            "store_titles" => config.store_titles = value == "true",
            "weekly_notice" => config.weekly_notice = value == "true",
            "retention_days" => {
                if let Ok(days) = value.parse::<u32>() {
                    config.retention_days = days.max(1);
                }
            }
            _ => {}
        }
    }
    config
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
            store_titles: true,
            weekly_notice: false,
            retention_days: 14,
        };
        save_config(&path, &config).unwrap();
        let loaded = load_config(&path);
        assert!(loaded.store_titles);
        assert!(!loaded.weekly_notice);
        assert_eq!(loaded.retention_days, 14);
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

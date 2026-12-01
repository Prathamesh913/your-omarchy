use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};

use crate::paths::Paths;

/// One focused window, from the moment it gained focus to the moment it lost it.
/// Written by `omarchy-wrapped-track`; read back by the slides.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FocusInterval {
    pub start: DateTime<FixedOffset>,
    pub end: DateTime<FixedOffset>,
    pub app: String,
    #[serde(default)]
    pub title: String,
}

impl FocusInterval {
    pub fn seconds(&self) -> i64 {
        (self.end - self.start).num_seconds()
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct AppUsage {
    pub app: String,
    pub seconds: u64,
}

/// Windows that are not "using an app": locks, idle screens, the tracker itself.
const IGNORED: [&str; 4] = ["hyprlock", "hypridle", "", "omarchy-wrapped"];

pub fn parse(raw: &str) -> Vec<FocusInterval> {
    raw.lines()
        .filter_map(|line| serde_json::from_str::<FocusInterval>(line.trim()).ok())
        .collect()
}

pub fn collect(paths: &Paths) -> Vec<AppUsage> {
    let store = crate::store::Store::at(paths.your_omarchy_state());
    let events = store.events();
    if events.is_empty() {
        // Before the store existed, intervals lived in a flat file.
        let raw = std::fs::read_to_string(paths.focus_log()).unwrap_or_default();
        return summarize(&parse(&raw));
    }
    from_events(&events)
}

/// Same aggregation as `summarize`, over store events.
pub fn from_events(events: &[crate::store::Event]) -> Vec<AppUsage> {
    let intervals: Vec<FocusInterval> = events
        .iter()
        .filter(|event| event.kind == "focus")
        .map(|event| FocusInterval {
            start: event.start,
            end: event.end,
            app: event.name.clone(),
            title: event.title.clone(),
        })
        .collect();
    summarize(&intervals)
}

/// Aggregates intervals per app, biggest first. Sub-2s blips are dropped so
/// focus flicker while alt-tabbing does not become a stat.
pub fn summarize(intervals: &[FocusInterval]) -> Vec<AppUsage> {
    let mut usage: Vec<AppUsage> = Vec::new();

    for interval in intervals {
        let seconds = interval.seconds();
        if seconds < 2
            || crate::text::is_self_app(&interval.app)
            || IGNORED.contains(&interval.app.to_lowercase().as_str())
        {
            continue;
        }
        match usage.iter_mut().find(|u| u.app == interval.app) {
            Some(existing) => existing.seconds += seconds as u64,
            None => usage.push(AppUsage {
                app: interval.app.clone(),
                seconds: seconds as u64,
            }),
        }
    }

    usage.sort_by_key(|a| std::cmp::Reverse(a.seconds));
    usage
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = r#"{"start":"2026-11-22T10:00:00+05:30","end":"2026-11-22T10:30:00+05:30","app":"Alacritty","title":"nvim"}
{"start":"2026-11-22T10:30:00+05:30","end":"2026-11-22T10:35:00+05:30","app":"zen","title":"docs"}
{"start":"2026-11-22T10:35:00+05:30","end":"2026-11-22T10:35:30+05:30","app":"Alacritty","title":"cargo"}
{"start":"2026-11-22T11:00:00+05:30","end":"2026-11-22T11:00:01+05:30","app":"zen","title":"blip"}
{"start":"2026-11-22T11:10:00+05:30","end":"2026-11-22T12:10:00+05:30","app":"hyprlock","title":""}
"#;

    #[test]
    fn adds_up_time_per_app() {
        let usage = summarize(&parse(LOG));
        assert_eq!(usage.len(), 2);
        assert_eq!(usage[0].app, "Alacritty");
        assert_eq!(usage[0].seconds, 1830);
        assert_eq!(usage[1].app, "zen");
        assert_eq!(usage[1].seconds, 300);
    }
}

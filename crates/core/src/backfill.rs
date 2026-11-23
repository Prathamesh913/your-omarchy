//! Reconstructs daily rollups from history that predates the tracker. Everything
//! written here is marked `backfilled`, and `Day::fill_from` refuses to overwrite a
//! measured value, so running this twice is harmless.

use std::collections::BTreeMap;

use chrono::NaiveDate;

use crate::paths::Paths;
use crate::store::{Day, Store};

#[derive(Debug, Default, Clone)]
pub struct Report {
    pub days_written: usize,
    pub first: Option<NaiveDate>,
    pub last: Option<NaiveDate>,
    /// Source -> days contributed.
    pub sources: BTreeMap<String, usize>,
}

pub fn run(paths: &Paths, store: &Store) -> Report {
    let _ = store.ensure();
    let mut filled: BTreeMap<NaiveDate, Day> = BTreeMap::new();

    let log = std::fs::read_to_string(paths.pacman_log()).unwrap_or_default();
    let pacman = crate::pacman::parse(&log);
    for (date, count) in &pacman.per_day {
        filled
            .entry(*date)
            .or_insert_with(|| Day::new(*date))
            .installs = *count as u32;
    }

    let screen = crate::screentime::collect(paths);
    for (date, hours) in &screen.days {
        let day = filled.entry(*date).or_insert_with(|| Day::new(*date));
        for (hour, minutes) in hours {
            if (*hour as usize) < 24 {
                day.screen[*hour as usize] = *minutes;
            }
        }
    }

    for plugin in &crate::plugins::collect(paths).all {
        if let Some(at) = plugin.installed_at {
            filled
                .entry(at.date_naive())
                .or_insert_with(|| Day::new(at.date_naive()))
                .plugins
                .push(plugin.name.clone());
        }
    }

    for (date, commits) in crate::git::commits_per_day(paths) {
        filled.entry(date).or_insert_with(|| Day::new(date)).commits = commits as u32;
    }

    let mut report = Report::default();
    for (date, backfill) in filled {
        let existing = store.day(date);
        let measured = existing
            .as_ref()
            .map(|day| {
                day.sources
                    .get("focus")
                    .map(|s| s == "measured")
                    .unwrap_or(false)
            })
            .unwrap_or(false);

        let mut day = existing.unwrap_or_else(|| Day::new(date));
        let before = snapshot(&day);
        day.fill_from(&backfill);
        if snapshot(&day) == before {
            continue;
        }

        if !measured {
            report.days_written += 1;
            report.first = Some(report.first.map_or(date, |first| first.min(date)));
            report.last = Some(report.last.map_or(date, |last| last.max(date)));
            for source in day.sources.keys() {
                if day.sources[source] == crate::store::BACKFILLED {
                    *report.sources.entry(source.clone()).or_default() += 1;
                }
            }
        }
        let _ = store.save_day(&day);
    }

    report
}

fn snapshot(day: &Day) -> (u64, u32, u32, u32, u32, usize, usize) {
    (
        day.focus_seconds(),
        day.screen_minutes(),
        day.installs,
        day.upgrades,
        day.commits,
        day.plugins.len(),
        day.agents.len(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_notices_new_data() {
        let date = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();
        let empty = Day::new(date);
        let mut full = Day::new(date);
        full.installs = 4;
        assert_ne!(snapshot(&empty), snapshot(&full));
    }
}

//! A period's numbers, read from the daily store. This is the boundary every recap
//! sits on: weekly, monthly and yearly decks all speak `PeriodSummary`.

use std::collections::BTreeMap;

use chrono::NaiveDate;

use crate::period::Period;
use crate::store::{Day, Store, MEASURED};

#[derive(Debug, Clone, Default)]
pub struct PeriodSummary {
    pub period: Period,
    pub focus: Vec<(String, u64)>,
    pub focus_total: u64,
    pub workspaces: Vec<(String, u64)>,
    pub screen_minutes: u32,
    pub screen_by_hour: [u32; 24],
    pub busiest_day: Option<(NaiveDate, u64)>,
    pub installs: u32,
    pub upgrades: u32,
    pub commits: u32,
    pub plugins: Vec<(NaiveDate, String)>,
    pub agents: Vec<(String, u64)>,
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
        for (workspace, seconds) in &day.workspaces {
            match summary
                .workspaces
                .iter_mut()
                .find(|(name, _)| name == workspace)
            {
                Some((_, total)) => *total += seconds,
                None => summary.workspaces.push((workspace.clone(), *seconds)),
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

    summary
        .focus
        .sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    summary.workspaces.sort_by(|a, b| b.1.cmp(&a.1));
    summary.agents.sort_by(|a, b| b.1.cmp(&a.1));
    summary.plugins.sort();
    summary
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
    use crate::store::Store;
    use chrono::NaiveDate;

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
    fn missing_days_are_simply_absent() {
        let store = store_with_days("empty");
        let summary = load(&store, Period::month_of(date(2026, 11, 1)));
        assert_eq!(summary.focus_total, 0);
        assert!(summary.days.is_empty());
        assert!(summary.busiest_day.is_none());
        let _ = std::fs::remove_dir_all(store.root());
    }
}

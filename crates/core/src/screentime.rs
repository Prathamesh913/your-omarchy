use std::collections::BTreeMap;

use chrono::{Duration, NaiveDate};

use crate::paths::Paths;

/// Per-day, per-hour minutes of screen-on time, written by the `omasot` plugin.
/// The plugin keeps roughly 30 days, so every number here is "tracked since".
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct Screen {
    /// Raw buckets: date -> hour -> minutes.
    pub days: Days,
    pub total_minutes: u32,
    pub days_tracked: usize,
    pub first_day: Option<NaiveDate>,
    pub last_day: Option<NaiveDate>,
    pub busiest_day: Option<(NaiveDate, u32)>,
    pub peak_hour: Option<(u8, u32)>,
    pub latest_hour: Option<u8>,
    pub longest_streak: usize,
    pub night_share: f32,
}

pub type Days = BTreeMap<NaiveDate, BTreeMap<u8, u32>>;

pub fn collect(paths: &Paths) -> Screen {
    parse(&std::fs::read_to_string(paths.screentime()).unwrap_or_default())
}

pub fn parse(raw: &str) -> Screen {
    parse_days(raw).map(from_days).unwrap_or_default()
}

/// Recompute every derived field after merging the live `omasot` file with the
/// durable daily rollups. The live file keeps ~30 days; the store keeps the
/// whole install.
pub fn from_days(days: Days) -> Screen {
    if days.is_empty() {
        return Screen::default();
    }

    let mut total_minutes = 0u32;
    let mut by_hour = [0u32; 24];
    let mut night = 0u32;
    let mut busiest: Option<(NaiveDate, u32)> = None;

    for (day, hours) in &days {
        let day_minutes: u32 = hours.values().sum();
        total_minutes += day_minutes;
        if busiest.map(|(_, m)| day_minutes > m).unwrap_or(true) {
            busiest = Some((*day, day_minutes));
        }
        for (hour, minutes) in hours {
            if *hour < 24 {
                by_hour[*hour as usize] += minutes;
                if *hour >= 22 || *hour < 5 {
                    night += minutes;
                }
            }
        }
    }

    let peak_hour = by_hour
        .iter()
        .enumerate()
        .max_by_key(|(_, minutes)| **minutes)
        .map(|(hour, minutes)| (hour as u8, *minutes));

    let latest_hour = (0u8..24).rev().find(|h| by_hour[*h as usize] >= 5);
    let days_tracked = days.len();
    let first_day = days.keys().next().copied();
    let last_day = days.keys().next_back().copied();
    let longest_streak = longest_streak(days.keys().copied());

    Screen {
        total_minutes,
        days_tracked,
        first_day,
        last_day,
        busiest_day: busiest,
        peak_hour,
        latest_hour,
        longest_streak,
        night_share: if total_minutes == 0 {
            0.0
        } else {
            night as f32 / total_minutes as f32
        },
        days,
    }
}

fn parse_days(raw: &str) -> Result<Days, serde_json::Error> {
    // JSON object keys are strings; parse them before handing out `u8`/`NaiveDate`.
    let by_string: BTreeMap<String, BTreeMap<String, u32>> = serde_json::from_str(raw)?;
    let mut days = BTreeMap::new();
    for (day, hours) in by_string {
        let Ok(date) = NaiveDate::parse_from_str(&day, "%Y-%m-%d") else {
            continue;
        };
        let hours = hours
            .into_iter()
            .filter_map(|(hour, minutes)| hour.parse::<u8>().ok().map(|h| (h, minutes)))
            .collect();
        days.insert(date, hours);
    }
    Ok(days)
}

fn longest_streak(days: impl Iterator<Item = NaiveDate>) -> usize {
    let mut best = 0;
    let mut run = 0;
    let mut previous: Option<NaiveDate> = None;
    for day in days {
        run = match previous {
            Some(last) if day - last == Duration::days(1) => run + 1,
            _ => 1,
        };
        best = best.max(run);
        previous = Some(day);
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
      "2026-10-23": {"08": 3, "20": 29, "21": 16},
      "2026-10-24": {"00": 1, "08": 23, "23": 40},
      "2026-10-25": {"14": 18, "20": 55, "21": 21},
      "2026-10-27": {"22": 12}
    }"#;

    #[test]
    fn finds_busiest_day_and_peak_hour() {
        let screen = parse(SAMPLE);
        assert_eq!(screen.total_minutes, 218);
        assert_eq!(screen.days_tracked, 4);
        assert_eq!(screen.busiest_day.unwrap().1, 94);
        assert_eq!(screen.busiest_day.unwrap().0.to_string(), "2026-10-25");
        assert_eq!(screen.peak_hour.unwrap().0, 20);
        assert_eq!(screen.latest_hour, Some(23));
        assert_eq!(screen.longest_streak, 3);
        assert!(screen.night_share > 0.2);
    }

    #[test]
    fn missing_file_is_empty_not_panicking() {
        let screen = parse("");
        assert_eq!(screen.total_minutes, 0);
        assert_eq!(screen.longest_streak, 0);
        assert_eq!(screen.latest_hour, None);
    }
}

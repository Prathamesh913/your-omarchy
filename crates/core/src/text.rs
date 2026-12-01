use chrono::{Datelike, NaiveDate};

/// `zen-browser-bin` -> `Zen Browser`. Package names are lower-case and hyphenated;
/// slides need something a human would say out loud.
pub fn title_case_package(package: &str) -> String {
    let trimmed = package
        .trim_end_matches("-bin")
        .trim_end_matches("-git")
        .trim_end_matches("-rs");
    let source = if trimmed.is_empty() { package } else { trimmed };

    source
        .split(['-', '_', '.'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The recap should never report itself as your most-used app.
pub fn is_self_app(class: &str) -> bool {
    let class = class.trim().to_lowercase();
    class == "your-omarchy"
        || class == "omarchy-wrapped"
        || class.starts_with("your-omarchy-track")
        || class.starts_with("omarchy-wrapped-track")
}

pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// `3961` -> `2d 18h`; for the big screen-time number.
pub fn span_minutes(minutes: u32) -> String {
    let days = minutes / (60 * 24);
    let hours = (minutes / 60) % 24;
    let mins = minutes % 60;
    match (days, hours, mins) {
        (0, 0, m) => format!("{m}m"),
        (0, h, 0) => format!("{h}h"),
        (0, h, m) => format!("{h}h {m}m"),
        (d, h, _) => format!("{d}d {h}h"),
    }
}

pub fn span_seconds(seconds: u64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    match (hours, minutes) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

pub fn month_day(date: NaiveDate) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!("{} {}", MONTHS[date.month0() as usize], date.day())
}

pub fn full_date(date: NaiveDate) -> String {
    format!("{} {}", month_day(date), date.year())
}

pub fn hour_label(hour: u8) -> String {
    let suffix = if hour < 12 { "am" } else { "pm" };
    let display = match hour % 12 {
        0 => 12,
        h => h,
    };
    format!("{display}{suffix}")
}

pub fn days_since(then: NaiveDate, now: NaiveDate) -> i64 {
    (now - then).num_days()
}

/// 9_204_311 -> "9.2M"; big token counts do not need six digits on a slide.
pub fn compact(n: u64) -> String {
    match n {
        0..=9_999 => thousands(n),
        10_000..=999_999 => format!("{:.0}k", n as f64 / 1_000.0),
        1_000_000..=999_999_999 => format!("{:.1}M", n as f64 / 1_000_000.0),
        _ => format!("{:.2}B", n as f64 / 1_000_000_000.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn titles_package_names() {
        assert_eq!(title_case_package("zen-browser-bin"), "Zen Browser");
        assert_eq!(title_case_package("hyprland"), "Hyprland");
        assert_eq!(title_case_package("1password-beta"), "1password Beta");
        assert_eq!(title_case_package("fcitx5-gtk"), "Fcitx5 Gtk");
    }

    #[test]
    fn groups_thousands() {
        assert_eq!(thousands(1_558), "1,558");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000_000), "1,000,000");
    }

    #[test]
    fn spans_read_naturally() {
        assert_eq!(span_minutes(3_961), "2d 18h");
        assert_eq!(span_minutes(125), "2h 5m");
        assert_eq!(span_minutes(9), "9m");
        assert_eq!(span_seconds(7_320), "2h 2m");
    }

    #[test]
    fn dates_and_hours() {
        assert_eq!(
            month_day(NaiveDate::from_ymd_opt(2026, 7, 30).unwrap()),
            "Jul 30"
        );
        assert_eq!(hour_label(0), "12am");
        assert_eq!(hour_label(13), "1pm");
    }
}

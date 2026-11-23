//! Week, month and year ranges. Weeks start on Monday, matching the ISO week an
//! Omarchy user would recognise from `date +%V`.

use chrono::{Datelike, Duration, Local, NaiveDate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Week,
    Month,
    Year,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Period {
    pub kind: Kind,
    pub start: NaiveDate,
}

impl Default for Period {
    fn default() -> Self {
        Self::week_of(Local::now().date_naive())
    }
}

impl Period {
    pub fn week_of(date: NaiveDate) -> Self {
        let monday = date - Duration::days(date.weekday().num_days_from_monday() as i64);
        Self {
            kind: Kind::Week,
            start: monday,
        }
    }

    pub fn month_of(date: NaiveDate) -> Self {
        Self {
            kind: Kind::Month,
            start: NaiveDate::from_ymd_opt(date.year(), date.month(), 1).unwrap_or(date),
        }
    }

    pub fn year_of(year: i32) -> Self {
        Self {
            kind: Kind::Year,
            start: NaiveDate::from_ymd_opt(year, 1, 1).unwrap_or_default(),
        }
    }

    /// Exclusive end of the period.
    pub fn end(&self) -> NaiveDate {
        match self.kind {
            Kind::Week => self.start + Duration::days(7),
            Kind::Month => {
                let (year, month) = if self.start.month() == 12 {
                    (self.start.year() + 1, 1)
                } else {
                    (self.start.year(), self.start.month() + 1)
                };
                NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(self.start)
            }
            Kind::Year => {
                NaiveDate::from_ymd_opt(self.start.year() + 1, 1, 1).unwrap_or(self.start)
            }
        }
    }

    pub fn contains(&self, date: NaiveDate) -> bool {
        date >= self.start && date < self.end()
    }

    pub fn previous(&self) -> Self {
        match self.kind {
            Kind::Week => Self {
                kind: self.kind,
                start: self.start - Duration::days(7),
            },
            Kind::Month => {
                let previous = self.start - Duration::days(1);
                Self::month_of(previous)
            }
            Kind::Year => Self::year_of(self.start.year() - 1),
        }
    }

    pub fn next(&self) -> Self {
        match self.kind {
            Kind::Week => Self {
                kind: self.kind,
                start: self.start + Duration::days(7),
            },
            Kind::Month => Self::month_of(self.end()),
            Kind::Year => Self::year_of(self.start.year() + 1),
        }
    }

    pub fn noun(&self) -> &'static str {
        match self.kind {
            Kind::Week => "week",
            Kind::Month => "month",
            Kind::Year => "year",
        }
    }

    pub fn short(&self) -> String {
        match self.kind {
            Kind::Week => format!("W{:02}", self.start.iso_week().week()),
            Kind::Month => self.start.format("%b").to_string(),
            Kind::Year => self.start.year().to_string(),
        }
    }

    pub fn label(&self) -> String {
        match self.kind {
            Kind::Week => {
                let last = self.end() - Duration::days(1);
                if self.start.month() == last.month() {
                    format!(
                        "{} – {}, {}",
                        self.start.format("%b %-d"),
                        last.format("%-d"),
                        last.year()
                    )
                } else {
                    format!(
                        "{} – {}, {}",
                        self.start.format("%b %-d"),
                        last.format("%b %-d"),
                        last.year()
                    )
                }
            }
            Kind::Month => self.start.format("%B %Y").to_string(),
            Kind::Year => self.start.year().to_string(),
        }
    }

    pub fn days(&self) -> Vec<NaiveDate> {
        let mut days = Vec::new();
        let mut cursor = self.start;
        while cursor < self.end() {
            days.push(cursor);
            cursor += Duration::days(1);
        }
        days
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn weeks_run_monday_to_sunday() {
        let period = Period::week_of(date(2026, 11, 22)); // a Sunday
        assert_eq!(period.start, date(2026, 11, 16));
        assert_eq!(period.end(), date(2026, 11, 23));
        assert!(period.contains(date(2026, 11, 22)));
        assert!(!period.contains(date(2026, 11, 23)));
        assert_eq!(period.short(), "W47");
    }

    #[test]
    fn months_and_years_roll_over() {
        let december = Period::month_of(date(2026, 12, 15));
        assert_eq!(december.end(), date(2027, 1, 1));
        assert_eq!(december.previous().start, date(2026, 11, 1));
        assert_eq!(december.next().start, date(2027, 1, 1));

        let year = Period::year_of(2026);
        assert_eq!(year.end(), date(2027, 1, 1));
        assert_eq!(year.previous().start, date(2025, 1, 1));
        assert_eq!(year.days().len(), 365);
    }

    #[test]
    fn labels_read_like_a_calendar() {
        assert_eq!(
            Period::week_of(date(2026, 11, 16)).label(),
            "Nov 16 – 22, 2026"
        );
        assert_eq!(
            Period::week_of(date(2026, 11, 30)).label(),
            "Nov 30 – Dec 6, 2026"
        );
        assert_eq!(
            Period::month_of(date(2026, 11, 15)).label(),
            "November 2026"
        );
    }
}

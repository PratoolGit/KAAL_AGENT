//! Cron scheduling for automation jobs.
//!
//! Supports the five-field form (`minute hour day month weekday`) with `*`,
//! lists, ranges and step values. Times are evaluated in UTC; the desktop UI
//! converts local times before saving.

use chrono::{DateTime, Datelike, Duration, Timelike, Utc};
use kaal_core::{KaalError, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CronSchedule {
    minutes: Vec<u32>,
    hours: Vec<u32>,
    days: Vec<u32>,
    months: Vec<u32>,
    weekdays: Vec<u32>,
    pub expression: String,
}

impl CronSchedule {
    pub fn parse(expression: &str) -> Result<Self> {
        let fields: Vec<&str> = expression.split_whitespace().collect();
        if fields.len() != 5 {
            return Err(KaalError::InvalidInput(format!(
                "cron expression needs 5 fields, got {}",
                fields.len()
            )));
        }
        Ok(Self {
            minutes: parse_field(fields[0], 0, 59)?,
            hours: parse_field(fields[1], 0, 23)?,
            days: parse_field(fields[2], 1, 31)?,
            months: parse_field(fields[3], 1, 12)?,
            weekdays: parse_field(fields[4], 0, 6)?,
            expression: expression.to_string(),
        })
    }

    /// Next occurrence strictly after `after`.
    pub fn next_after(&self, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let mut candidate = after
            .with_second(0)?
            .with_nanosecond(0)?
            .checked_add_signed(Duration::minutes(1))?;
        // Four years covers leap-day schedules.
        for _ in 0..(60 * 24 * 366 * 4) {
            if self.matches(&candidate) {
                return Some(candidate);
            }
            candidate = candidate.checked_add_signed(Duration::minutes(1))?;
        }
        None
    }

    pub fn matches(&self, at: &DateTime<Utc>) -> bool {
        self.minutes.contains(&at.minute())
            && self.hours.contains(&at.hour())
            && self.days.contains(&at.day())
            && self.months.contains(&at.month())
            && self.weekdays.contains(&weekday(at))
    }
}

fn weekday(at: &DateTime<Utc>) -> u32 {
    // chrono: Monday = 0 .. Sunday = 6; cron: Sunday = 0 .. Saturday = 6.
    (at.weekday().num_days_from_sunday()) % 7
}

fn parse_field(field: &str, min: u32, max: u32) -> Result<Vec<u32>> {
    let mut values = Vec::new();
    for part in field.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err(KaalError::InvalidInput("empty cron field".into()));
        }
        let (range, step) = match part.split_once('/') {
            Some((range, step)) => {
                let step: u32 = step
                    .parse()
                    .map_err(|_| KaalError::InvalidInput(format!("bad cron step `{part}`")))?;
                if step == 0 {
                    return Err(KaalError::InvalidInput("cron step cannot be 0".into()));
                }
                (range, step)
            }
            None => (part, 1),
        };
        let (start, end) = if range == "*" {
            (min, max)
        } else if let Some((start, end)) = range.split_once('-') {
            let start: u32 = start
                .parse()
                .map_err(|_| KaalError::InvalidInput(format!("bad cron value `{part}`")))?;
            let end: u32 = end
                .parse()
                .map_err(|_| KaalError::InvalidInput(format!("bad cron value `{part}`")))?;
            (start, end)
        } else {
            let value: u32 = range
                .parse()
                .map_err(|_| KaalError::InvalidInput(format!("bad cron value `{part}`")))?;
            if part.contains('/') {
                (value, max)
            } else {
                (value, value)
            }
        };
        if start < min || end > max || start > end {
            return Err(KaalError::InvalidInput(format!(
                "cron value `{part}` is outside {min}-{max}"
            )));
        }
        let mut value = start;
        while value <= end {
            values.push(value);
            value += step;
        }
    }
    values.sort_unstable();
    values.dedup();
    Ok(values)
}

/// Human-readable summary for the UI.
pub fn describe(expression: &str) -> Result<String> {
    let schedule = CronSchedule::parse(expression)?;
    let next = schedule.next_after(Utc::now());
    Ok(match next {
        Some(next) => format!(
            "`{}` — next run {}",
            schedule.expression,
            next.format("%Y-%m-%d %H:%M UTC")
        ),
        None => format!("`{}` — never runs", schedule.expression),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, d, h, min, 0).unwrap()
    }

    #[test]
    fn parses_and_matches_basic_schedules() {
        let schedule = CronSchedule::parse("*/15 * * * *").unwrap();
        assert_eq!(schedule.minutes, vec![0, 15, 30, 45]);
        assert!(schedule.matches(&at(2026, 1, 1, 9, 30)));
        assert!(!schedule.matches(&at(2026, 1, 1, 9, 31)));
    }

    #[test]
    fn next_after_is_strictly_in_the_future() {
        let schedule = CronSchedule::parse("0 9 * * *").unwrap();
        let next = schedule.next_after(at(2026, 1, 1, 9, 0)).unwrap();
        assert_eq!(next, at(2026, 1, 2, 9, 0));
        let next = schedule.next_after(at(2026, 1, 1, 8, 59)).unwrap();
        assert_eq!(next, at(2026, 1, 1, 9, 0));
    }

    #[test]
    fn weekday_ranges_work() {
        let schedule = CronSchedule::parse("30 8 * * 1-5").unwrap();
        // 2026-01-02 is a Friday; 2026-01-03 is a Saturday.
        assert!(schedule.matches(&at(2026, 1, 2, 8, 30)));
        assert!(!schedule.matches(&at(2026, 1, 3, 8, 30)));
        let next = schedule.next_after(at(2026, 1, 2, 9, 0)).unwrap();
        assert_eq!(next, at(2026, 1, 5, 8, 30));
    }

    #[test]
    fn lists_and_ranges_combine() {
        let schedule = CronSchedule::parse("0 0 1,15 * *").unwrap();
        assert_eq!(schedule.days, vec![1, 15]);
        assert!(schedule.matches(&at(2026, 3, 15, 0, 0)));
        assert!(!schedule.matches(&at(2026, 3, 16, 0, 0)));
    }

    #[test]
    fn invalid_expressions_are_rejected() {
        assert!(CronSchedule::parse("* * *").is_err());
        assert!(CronSchedule::parse("60 * * * *").is_err());
        assert!(CronSchedule::parse("* * 0 * *").is_err());
        assert!(CronSchedule::parse("*/0 * * * *").is_err());
        assert!(CronSchedule::parse("a * * * *").is_err());
    }

    #[test]
    fn describe_includes_the_next_run() {
        let text = describe("0 9 * * *").unwrap();
        assert!(text.contains("next run"));
    }
}

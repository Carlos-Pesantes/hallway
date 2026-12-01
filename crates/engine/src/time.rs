//! Times as the person reads them, in their time zone, clock and date order. All calendar work
//! goes through chrono and chrono-tz (AGENTS.md rule 12).

use std::str::FromStr;

use chrono::{DateTime, Datelike, FixedOffset, NaiveDate, NaiveDateTime, Offset, TimeZone, Utc};
use serde::{Deserialize, Serialize};

/// A time zone: an IANA zone (`Europe/Berlin`), which follows daylight saving, or a fixed
/// offset where no zone is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Named(chrono_tz::Tz),
    Fixed(FixedOffset),
}

impl Default for Zone {
    fn default() -> Self {
        Zone::Fixed(Utc.fix())
    }
}

impl Zone {
    /// An IANA name (`Europe/Berlin`, `UTC`) or an offset (`+02:00`, `-0530`).
    pub fn parse(text: &str) -> Option<Zone> {
        let text = text.trim();
        if let Ok(tz) = chrono_tz::Tz::from_str(text) {
            return Some(Zone::Named(tz));
        }
        let digits: String = text.trim_start_matches(['+', '-']).chars().filter(char::is_ascii_digit).collect();
        if digits.len() != 4 || !text.starts_with(['+', '-']) {
            return None;
        }
        let hours: i32 = digits[..2].parse().ok()?;
        let minutes: i32 = digits[2..].parse().ok()?;
        let secs = (hours * 60 + minutes) * 60;
        FixedOffset::east_opt(if text.starts_with('-') { -secs } else { secs }).map(Zone::Fixed)
    }

    /// A zone from minutes east of UTC.
    pub fn from_offset_minutes(minutes: i32) -> Zone {
        FixedOffset::east_opt(minutes.clamp(-14 * 60, 14 * 60).saturating_mul(60)).map_or_else(Zone::default, Zone::Fixed)
    }

    /// The name: `Europe/Berlin`, or `+02:00`.
    pub fn name(&self) -> String {
        match self {
            Zone::Named(tz) => tz.name().to_string(),
            Zone::Fixed(o) => o.to_string(),
        }
    }

    /// Wall-clock time here at `t`.
    pub fn local(&self, t: DateTime<Utc>) -> NaiveDateTime {
        match self {
            Zone::Named(tz) => t.with_timezone(tz).naive_local(),
            Zone::Fixed(o) => t.with_timezone(o).naive_local(),
        }
    }

    pub fn date(&self, t: DateTime<Utc>) -> NaiveDate {
        self.local(t).date()
    }

    /// The instant a wall-clock time here names. In a daylight-saving gap there is none; in the
    /// repeated hour, the earlier.
    pub fn to_utc(&self, local: NaiveDateTime) -> Option<DateTime<Utc>> {
        match self {
            Zone::Named(tz) => tz.from_local_datetime(&local).earliest().map(|t| t.with_timezone(&Utc)),
            Zone::Fixed(o) => o.from_local_datetime(&local).earliest().map(|t| t.with_timezone(&Utc)),
        }
    }
}

/// 24-hour (`15:04`) or 12-hour (`3:04 PM`) times.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hours {
    #[default]
    #[serde(rename = "24h")]
    H24,
    #[serde(rename = "12h")]
    H12,
}

/// `November 3` or `3 November`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Dates {
    #[default]
    MonthDay,
    DayMonth,
}

/// How times read: the zone, the clock and the date order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Local {
    pub zone: Zone,
    pub hours: Hours,
    pub dates: Dates,
}

/// What the person chose; `None` follows the system ("auto").
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeChoices {
    /// An IANA name or an offset (`Zone::parse`).
    pub zone: Option<String>,
    pub hours: Option<Hours>,
    pub dates: Option<Dates>,
}

impl TimeChoices {
    /// The choices over what the system gives.
    pub fn resolve(&self, system: &Local) -> Local {
        Local {
            zone: self.zone.as_deref().and_then(Zone::parse).unwrap_or(system.zone),
            hours: self.hours.unwrap_or(system.hours),
            dates: self.dates.unwrap_or(system.dates),
        }
    }
}

/// Regions whose people mostly read a 12-hour clock, and those that write the month first. What
/// "auto" means for a locale; the person can choose either way.
const TWELVE_HOUR: &[&str] = &["US", "CA", "AU", "NZ", "PH", "IN", "PK", "BD", "EG", "SA", "JO", "MY"];
const MONTH_FIRST: &[&str] = &["US", "PH", "FM", "MH", "PW"];

impl Local {
    /// The clock and date order a locale's region uses (`en-US`, `en_GB.UTF-8`, `de`), in `zone`.
    /// A locale without a region keeps the defaults (24-hour, month first).
    pub fn for_locale(locale: &str, zone: Zone) -> Local {
        let tag = locale.split(['.', '@']).next().unwrap_or_default();
        let region = tag.split(['-', '_']).skip(1).find(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic())).map(str::to_ascii_uppercase);
        let Some(region) = region else { return Local { zone, ..Local::default() } };
        Local {
            zone,
            hours: if TWELVE_HOUR.contains(&region.as_str()) { Hours::H12 } else { Hours::H24 },
            dates: if MONTH_FIRST.contains(&region.as_str()) { Dates::MonthDay } else { Dates::DayMonth },
        }
    }

    /// The time a message was sent: `15:04` or `3:04 PM`.
    pub(crate) fn clock(&self, t: DateTime<Utc>) -> String {
        let l = self.zone.local(t);
        match self.hours {
            Hours::H24 => l.format("%H:%M").to_string(),
            Hours::H12 => l.format("%-I:%M %p").to_string(),
        }
    }

    /// Full date and time for tooltips: `Saturday, November 28, 2026 at 3:04 PM` or
    /// `Saturday, 28 November 2026 at 15:04`.
    pub(crate) fn full(&self, t: DateTime<Utc>) -> String {
        let l = self.zone.local(t);
        let date = match self.dates {
            Dates::MonthDay => l.format("%A, %B %-d, %Y").to_string(),
            Dates::DayMonth => l.format("%A, %-d %B %Y").to_string(),
        };
        format!("{date} at {}", self.clock(t))
    }

    pub(crate) fn date(&self, t: DateTime<Utc>) -> NaiveDate {
        self.zone.date(t)
    }

    /// The divider above a day's messages: "Today", "Yesterday", "Monday, November 23",
    /// "November 3", "November 3, 2025" (or "Monday 23 November", "3 November 2025").
    pub(crate) fn day(&self, d: NaiveDate, today: NaiveDate) -> String {
        let days = (today - d).num_days();
        let f = |month_day: &str, day_month: &str| d.format(if self.dates == Dates::MonthDay { month_day } else { day_month }).to_string();
        match days {
            0 => "Today".into(),
            1 => "Yesterday".into(),
            2..=6 => f("%A, %B %-d", "%A %-d %B"),
            _ if d.year() == today.year() => f("%B %-d", "%-d %B"),
            _ => f("%B %-d, %Y", "%-d %B %Y"),
        }
    }

    /// When a thread last had a reply or a meeting is scheduled: the time today, "Yesterday",
    /// "Tomorrow", or "Nov 3" / "3 Nov".
    pub(crate) fn short(&self, t: DateTime<Utc>, now: DateTime<Utc>) -> String {
        let (d, today) = (self.date(t), self.date(now));
        match (today - d).num_days() {
            0 => self.clock(t),
            1 => "Yesterday".into(),
            -1 => "Tomorrow".into(),
            _ => d.format(if self.dates == Dates::MonthDay { "%b %-d" } else { "%-d %b" }).to_string(),
        }
    }
}

/// A time of day as people type it: `15:30`, `9:00`, `3:30pm`, `3pm`, `3:30 PM`.
pub(crate) fn parse_time_of_day(text: &str) -> Option<chrono::NaiveTime> {
    let t = text.trim().to_ascii_lowercase().replace(' ', "");
    for f in ["%H:%M", "%I:%M%p", "%I%p"] {
        if let Ok(time) = chrono::NaiveTime::parse_from_str(&t, f) {
            return Some(time);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, TimeZone, Utc};

    use super::{Dates, Hours, Local, Zone};

    #[test]
    fn days_read_naturally() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 24).unwrap();
        let back = |n| today - chrono::Duration::days(n);
        let l = Local::default();
        assert_eq!(l.day(today, today), "Today");
        assert_eq!(l.day(back(1), today), "Yesterday");
        assert!(l.day(back(3), today).starts_with("Saturday"));
        assert!(!l.day(back(40), today).contains("2026"));
        assert!(l.day(back(400), today).contains("2025"));
        let now = Utc.with_ymd_and_hms(2026, 11, 24, 15, 0, 0).unwrap();
        assert_eq!(l.short(now + chrono::Duration::days(1), now), "Tomorrow");
        assert_eq!(l.short(now - chrono::Duration::days(1), now), "Yesterday");
    }

    #[test]
    fn a_named_zone_follows_daylight_saving_where_an_offset_cannot() {
        let berlin = Zone::parse("Europe/Berlin").unwrap();
        let summer = Utc.with_ymd_and_hms(2026, 7, 1, 12, 0, 0).unwrap();
        let winter = Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap();
        let l = Local { zone: berlin, ..Local::default() };
        assert_ne!(l.clock(summer), l.clock(winter), "the same UTC hour reads an hour apart");
        let fixed = Local { zone: Zone::parse("+01:00").unwrap(), ..Local::default() };
        assert_eq!(fixed.clock(summer), fixed.clock(winter));
    }

    #[test]
    fn a_locales_region_picks_the_clock_and_date_order() {
        let us = Local::for_locale("en_US.UTF-8", Zone::default());
        let gb = Local::for_locale("en-GB", Zone::default());
        assert_eq!((us.hours, us.dates), (Hours::H12, Dates::MonthDay));
        assert_eq!((gb.hours, gb.dates), (Hours::H24, Dates::DayMonth));
        let t = Utc.with_ymd_and_hms(2026, 11, 3, 15, 4, 0).unwrap();
        assert!(us.clock(t).ends_with("PM") && !gb.clock(t).contains('M'));
        let d = NaiveDate::from_ymd_opt(2026, 11, 3).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        assert!(gb.day(d, today).starts_with('3') && us.day(d, today).starts_with("November"));
    }
}

// SPDX-License-Identifier: GPL-3.0-only
//! Calendar dates without a time zone (Java's LocalDate), as RideCtrl stores them: yyyy-MM-dd.
//! Moments are epoch millis; the phone's time zone comes from GLib.

use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Date {
    pub y: i32,
    pub m: u32,
    pub d: u32,
}

fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
    }
}

impl Date {
    pub fn new(y: i32, m: u32, d: u32) -> Option<Date> {
        if !(1..=12).contains(&m) || d < 1 || d > days_in_month(y, m) {
            return None;
        }
        Some(Date { y, m, d })
    }

    /// yyyy-MM-dd.
    pub fn parse(s: &str) -> Option<Date> {
        let s = s.trim();
        let mut it = s.splitn(3, '-');
        let y: i32 = it.next()?.parse().ok()?;
        let m: u32 = it.next()?.parse().ok()?;
        let d: u32 = it.next()?.parse().ok()?;
        if s.len() < 10 {
            return None;
        }
        Date::new(y, m, d)
    }

    /// Days since 1970-01-01 (Howard Hinnant's algorithm).
    pub fn epoch_day(self) -> i64 {
        let y = if self.m <= 2 { self.y as i64 - 1 } else { self.y as i64 };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let mp = (self.m as i64 + 9) % 12;
        let doy = (153 * mp + 2) / 5 + self.d as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146097 + doe - 719468
    }

    pub fn from_epoch_day(z: i64) -> Date {
        let z = z + 719468;
        let era = if z >= 0 { z } else { z - 146096 } / 146097;
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        Date { y: (if m <= 2 { y + 1 } else { y }) as i32, m, d }
    }

    pub fn plus_days(self, n: i64) -> Date {
        Date::from_epoch_day(self.epoch_day() + n)
    }

    pub fn days_until(self, other: Date) -> i64 {
        other.epoch_day() - self.epoch_day()
    }

    /// Whole months from self to other (ChronoUnit.MONTHS.between).
    pub fn months_until(self, other: Date) -> i64 {
        let mut m = (other.y as i64 - self.y as i64) * 12 + other.m as i64 - self.m as i64;
        if m > 0 && other.d < self.d {
            m -= 1;
        } else if m < 0 && other.d > self.d {
            m += 1;
        }
        m
    }

    /// 1 = Monday … 7 = Sunday.
    pub fn weekday(self) -> u32 {
        ((self.epoch_day() + 3).rem_euclid(7) + 1) as u32
    }

    /// The date of [week] (ISO week numbering) Monday in [year], if such a week exists.
    pub fn iso_week_monday(year: i32, week: u32) -> Option<Date> {
        let jan4 = Date::new(year, 1, 4)?;
        let week1_monday = jan4.plus_days(-(jan4.weekday() as i64 - 1));
        let d = week1_monday.plus_days((week as i64 - 1) * 7);
        // The ISO year of that Monday's Thursday must still be [year].
        let thu = d.plus_days(3);
        if thu.y != year {
            return None;
        }
        Some(d)
    }

    pub fn iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.y, self.m, self.d)
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.iso())
    }
}

pub fn parse(s: Option<&str>) -> Option<Date> {
    s.and_then(Date::parse)
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// For checking on a device: RIDECTRL_TODAY=yyyy-MM-dd pretends it's that day.
fn fake_today() -> Option<Date> {
    crate::hook!("RIDECTRL_TODAY").ok().and_then(|s| Date::parse(&s))
}

/// Today in the phone's time zone.
pub fn today() -> Date {
    if let Some(d) = fake_today() {
        return d;
    }
    local_date(now_ms())
}

/// The local calendar date of a moment.
pub fn local_date(ms: i64) -> Date {
    let (d, _, _) = local_parts(ms);
    d
}

/// The local date, hour and minute of a moment.
pub fn local_parts(ms: i64) -> (Date, u32, u32) {
    match gtk::glib::DateTime::from_unix_local(ms.div_euclid(1000)) {
        Ok(dt) => (Date::new(dt.year(), dt.month() as u32, dt.day_of_month() as u32).unwrap_or(Date { y: 1970, m: 1, d: 1 }), dt.hour() as u32, dt.minute() as u32),
        Err(_) => (Date::from_epoch_day(ms.div_euclid(86_400_000)), 0, 0),
    }
}

/// Epoch millis of a local date and time.
pub fn local_ms(d: Date, hour: u32, minute: u32) -> i64 {
    let tz = gtk::glib::TimeZone::local();
    gtk::glib::DateTime::new(&tz, d.y, d.m as i32, d.d as i32, hour as i32, minute as i32, 0.0).map(|dt| dt.to_unix() * 1000).unwrap_or(d.epoch_day() * 86_400_000)
}

/// The current local hour and minute.
pub fn now_hm() -> (u32, u32) {
    // Test builds: RIDECTRL_TEST_HOUR=10 makes it that hour (the daily checks wait for 09:00 and 03:00).
    #[cfg(feature = "testhooks")]
    if let Some(h) = crate::hook!("RIDECTRL_TEST_HOUR").ok().and_then(|h| h.parse::<u32>().ok()).filter(|h| *h < 24) {
        return (h, 0);
    }
    let (_, h, m) = local_parts(now_ms());
    (h, m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for z in [-1000, 0, 1, 365, 19000, 20000, 25000] {
            assert_eq!(Date::from_epoch_day(z).epoch_day(), z);
        }
        assert_eq!(Date::parse("1970-01-01").unwrap().epoch_day(), 0);
        assert_eq!(Date::parse("2024-02-29").unwrap().plus_days(1).iso(), "2024-03-01");
        assert!(Date::parse("2023-02-29").is_none());
        assert_eq!(Date::parse("2026-12-13").unwrap().weekday(), 7);
    }

    #[test]
    fn months() {
        let a = Date::parse("2023-06-15").unwrap();
        assert_eq!(a.months_until(Date::parse("2023-07-14").unwrap()), 0);
        assert_eq!(a.months_until(Date::parse("2023-07-15").unwrap()), 1);
        assert_eq!(a.months_until(Date::parse("2024-06-15").unwrap()), 12);
    }

    #[test]
    fn iso_weeks() {
        assert_eq!(Date::iso_week_monday(2023, 24).unwrap().iso(), "2023-06-12");
        assert_eq!(Date::iso_week_monday(2020, 53).unwrap().iso(), "2020-12-28");
        assert!(Date::iso_week_monday(2023, 53).is_none());
    }
}

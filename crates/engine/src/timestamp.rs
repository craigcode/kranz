//! UTC timestamps in Kranz's signed records.
//!
//! UTC offsets are normalized on input. Existing hashes cover the exact
//! fractional width (0, 3, 6 or 9 digits), including otherwise redundant
//! zeros. Machine records use Z and human-facing RFC 3339 uses +00:00.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::cmp::Ordering;
use std::fmt::{self, Write};
use std::ops::{Add, Sub};
use time::format_description::well_known::Rfc3339;
use time::{Date, OffsetDateTime, SignedDuration, UtcDateTime};

/// An instant in UTC. Keep an explicit marker for a historical :60 because
/// normalizing it to the final nanosecond of :59 changes the signed bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Timestamp {
    utc: UtcDateTime,
    leap: bool,
}

impl Timestamp {
    const YEARS: std::ops::RangeInclusive<i32> = -262143..=262142;

    pub fn now() -> Self {
        Self {
            utc: UtcDateTime::now(),
            leap: false,
        }
    }

    fn new(utc: UtcDateTime, leap: bool) -> Option<Self> {
        // Retain the old calendar bounds for numeric input and arithmetic.
        Self::YEARS
            .contains(&utc.year())
            .then_some(Self { utc, leap })
    }

    pub fn from_timestamp(seconds: i64, nanos: u32) -> Option<Self> {
        let leap = nanos >= 1_000_000_000;
        if leap && (nanos >= 2_000_000_000 || seconds.rem_euclid(60) != 59) {
            return None;
        }
        let utc = UtcDateTime::from_unix_timestamp(seconds)
            .ok()?
            .replace_nanosecond(nanos % 1_000_000_000)
            .ok()?;
        Self::new(utc, leap)
    }

    pub fn from_timestamp_millis(millis: i64) -> Option<Self> {
        Self::new(
            UtcDateTime::from_unix_timestamp_nanos(i128::from(millis) * 1_000_000).ok()?,
            false,
        )
    }

    pub fn from_ymd_hms(
        year: i32,
        month: u8,
        day: u8,
        hour: u8,
        minute: u8,
        second: u8,
    ) -> Option<Self> {
        let date = Date::from_calendar_date(year, month.try_into().ok()?, day).ok()?;
        Self::new(date.with_hms(hour, minute, second).ok()?.as_utc(), false)
    }

    pub fn parse_from_rfc3339(raw: &str) -> Result<Self, &'static str> {
        const INVALID: &str = "invalid RFC 3339 timestamp";
        // Signed calendar years occur in archived records outside 0000..9999.
        // Parse in a year with the same leap cycle, then restore the actual
        // year before applying the offset. Never slice through a UTF-8 scalar.
        let mut value = std::borrow::Cow::Borrowed(raw);
        let mut extended_year = None;
        if raw.starts_with(['+', '-']) {
            let (year, rest) = raw[1..].split_once('-').ok_or(INVALID)?;
            if year.len() < 4 || !year.bytes().all(|b| b.is_ascii_digit()) {
                return Err(INVALID);
            }
            let year = raw[..year.len() + 1].parse::<i32>().map_err(|_| INVALID)?;
            value = format!("{}-{rest}", 2000 + year.rem_euclid(400)).into();
            if !Self::YEARS.contains(&year) {
                return Err(INVALID);
            }
            extended_year = Some(year);
        }
        if !matches!(value.as_bytes().get(10), Some(b'T' | b't' | b' ')) {
            return Err(INVALID);
        }
        let leap = value.get(17..19) == Some("60");
        if leap {
            value.to_mut().replace_range(17..19, "59");
        }
        let mut parsed = OffsetDateTime::parse(&value, &Rfc3339).map_err(|_| INVALID)?;
        if let Some(year) = extended_year {
            parsed = parsed.replace_year(year).map_err(|_| INVALID)?;
        }
        Self::new(parsed.checked_to_utc().ok_or(INVALID)?, leap).ok_or(INVALID)
    }

    pub fn date(self) -> Date {
        self.utc.date()
    }

    pub fn timestamp(self) -> i64 {
        self.utc.unix_timestamp()
    }

    pub fn timestamp_millis(self) -> i64 {
        self.timestamp() * 1_000 + i64::from(self.utc.millisecond()) + i64::from(self.leap) * 1_000
    }

    pub fn timestamp_nanos_opt(self) -> Option<i64> {
        (self.utc.unix_timestamp_nanos() + i128::from(self.leap) * 1_000_000_000)
            .try_into()
            .ok()
    }

    pub fn checked_add(self, delta: SignedDuration) -> Option<Self> {
        if self.leap {
            // Inside the extra second, keep :60. Moving backwards out of it
            // crosses the preceding :59 before returning to ordinary time.
            let nanos = i128::from(self.utc.nanosecond()) + delta.whole_nanoseconds();
            if (0..1_000_000_000).contains(&nanos) {
                return Self::new(self.utc.checked_add(delta)?, true);
            }
            if nanos < 0 {
                return Self::new(
                    self.utc
                        .checked_add(delta.checked_add(SignedDuration::SECOND)?)?,
                    false,
                );
            }
        }
        Self::new(self.utc.checked_add(delta)?, false)
    }

    pub fn checked_sub(self, delta: SignedDuration) -> Option<Self> {
        self.checked_add(delta.checked_neg()?)
    }

    fn render(
        self,
        out: &mut impl Write,
        separator: char,
        fractions: bool,
        suffix: &str,
    ) -> fmt::Result {
        let (hour, min, sec, nanos) = self.utc.as_hms_nano();
        let sec = sec + u8::from(self.leap);
        write!(out, "{}{separator}{hour:02}:{min:02}:{sec:02}", self.date())?;
        if fractions && nanos != 0 {
            if nanos.is_multiple_of(1_000_000) {
                write!(out, ".{:03}", nanos / 1_000_000)?;
            } else if nanos.is_multiple_of(1_000) {
                write!(out, ".{:06}", nanos / 1_000)?;
            } else {
                write!(out, ".{nanos:09}")?;
            }
        }
        out.write_str(suffix)
    }

    pub fn to_rfc3339(self) -> String {
        let mut s = String::with_capacity(35);
        self.render(&mut s, 'T', true, "+00:00")
            .expect("writing to a String");
        s
    }

    pub fn to_rfc3339_seconds(self) -> String {
        let mut s = String::with_capacity(20);
        self.render(&mut s, 'T', false, "Z")
            .expect("writing to a String");
        s
    }
}

impl std::str::FromStr for Timestamp {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse_from_rfc3339(s)
    }
}

impl std::ops::AddAssign<SignedDuration> for Timestamp {
    fn add_assign(&mut self, delta: SignedDuration) {
        *self = *self + delta;
    }
}

impl std::ops::SubAssign<SignedDuration> for Timestamp {
    fn sub_assign(&mut self, delta: SignedDuration) {
        *self = *self - delta;
    }
}

impl Default for Timestamp {
    fn default() -> Self {
        Self {
            utc: UtcDateTime::UNIX_EPOCH,
            leap: false,
        }
    }
}

impl Ord for Timestamp {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.timestamp(), self.leap, self.utc.nanosecond()).cmp(&(
            other.timestamp(),
            other.leap,
            other.utc.nanosecond(),
        ))
    }
}

impl PartialOrd for Timestamp {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Add<SignedDuration> for Timestamp {
    type Output = Self;

    fn add(self, delta: SignedDuration) -> Self {
        self.checked_add(delta).expect("timestamp overflow")
    }
}

impl Sub<SignedDuration> for Timestamp {
    type Output = Self;

    fn sub(self, delta: SignedDuration) -> Self {
        self.checked_sub(delta).expect("timestamp underflow")
    }
}

impl Sub for Timestamp {
    type Output = SignedDuration;

    fn sub(self, other: Self) -> SignedDuration {
        let mut delta = self.utc - other.utc;
        // Historical elapsed times count calendar days first and adjust
        // only the within-day difference for a represented leap second.
        let (left, right) = (self.utc.as_hms(), other.utc.as_hms());
        if self.leap && left >= right {
            delta += SignedDuration::SECOND;
        }
        if other.leap && right >= left {
            delta -= SignedDuration::SECOND;
        }
        delta
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.render(f, ' ', true, " UTC")
    }
}

// Serialization owns the canonical spelling even if Debug changes later.
struct WireTimestamp(Timestamp);

impl fmt::Display for WireTimestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.render(f, 'T', true, "Z")
    }
}

impl fmt::Debug for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&WireTimestamp(*self), f)
    }
}

impl Serialize for Timestamp {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&WireTimestamp(*self))
    }
}

impl<'de> Deserialize<'de> for Timestamp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ParseTimestamp;

        impl serde::de::Visitor<'_> for ParseTimestamp {
            type Value = Timestamp;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an RFC 3339 timestamp")
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Timestamp, E> {
                value.parse().map_err(E::custom)
            }
        }

        deserializer.deserialize_str(ParseTimestamp)
    }
}

pub(crate) fn parse_date(value: &str) -> Result<Date, time::error::Parse> {
    Date::parse(
        value,
        time::macros::format_description!("[year]-[month]-[day]"),
    )
}

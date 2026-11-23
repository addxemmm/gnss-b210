//! GPS time scale.
//!
//! Internally everything is GPS time: a week number plus seconds of week.
//! GPS time is a continuous scale (no leap seconds); UTC is only produced at
//! the output boundary.  References: IS-GPS-200 §3.3.4 (GPS/UTC relationship)
//! and §20.3.4.5 (reference times).

/// Seconds in a GPS week.
pub const SECONDS_PER_WEEK: f64 = 604_800.0;
/// Days between the Unix epoch (1970-01-01) and the GPS epoch (1980-01-06).
pub const GPS_EPOCH_DAYS: i64 = 3_657;
/// GPS week of 2026 (useful for sanity checks / leap-second defaults).
pub const DEFAULT_LEAP_SECONDS: i32 = 18;

/// A GPS epoch expressed as week + seconds of week.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GpsTime {
    pub week: i32,
    pub tow: f64,
}

impl GpsTime {
    /// Construct and normalise `tow` into `[0, 604800)`.
    pub fn new(week: i32, tow: f64) -> Self {
        let mut t = Self { week, tow };
        t.normalize();
        t
    }

    /// Absolute GPS seconds since 1980-01-06T00:00:00 (GPS).
    pub fn absolute(&self) -> f64 {
        self.week as f64 * SECONDS_PER_WEEK + self.tow
    }

    /// Build from absolute GPS seconds.
    pub fn from_absolute(seconds: f64) -> Self {
        let week = (seconds / SECONDS_PER_WEEK).floor() as i32;
        let tow = seconds - week as f64 * SECONDS_PER_WEEK;
        Self { week, tow }
    }

    /// Add a duration in seconds.
    pub fn add_seconds(&self, dt: f64) -> Self {
        Self::from_absolute(self.absolute() + dt)
    }

    /// Seconds elapsed since another GPS time (self - other).
    pub fn since(&self, other: &GpsTime) -> f64 {
        self.absolute() - other.absolute()
    }

    fn normalize(&mut self) {
        while self.tow >= SECONDS_PER_WEEK {
            self.tow -= SECONDS_PER_WEEK;
            self.week += 1;
        }
        while self.tow < 0.0 {
            self.tow += SECONDS_PER_WEEK;
            self.week -= 1;
        }
    }
}

/// Days from 1970-01-01 to the given proleptic Gregorian date.
///
/// Standard days-from-civil algorithm (public-domain calendar arithmetic).
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = ((month + 9) % 12) as i64;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Inverse of [`days_from_civil`].
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

/// GPS seconds (since 1980-01-06) from a civil date/time already expressed in
/// GPS time (i.e. no leap-second correction).
pub fn gps_seconds_from_civil(
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: f64,
) -> f64 {
    let days = days_from_civil(year, month, day) - GPS_EPOCH_DAYS;
    days as f64 * 86_400.0 + hour as f64 * 3600.0 + minute as f64 * 60.0 + second
}

/// Build a GPS time from a GPS civil date/time.
pub fn from_gps_civil(
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: f64,
) -> GpsTime {
    GpsTime::from_absolute(gps_seconds_from_civil(
        year, month, day, hour, minute, second,
    ))
}

/// Build a GPS time from a UTC civil date/time.
pub fn from_utc_civil(
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: f64,
    leap_seconds: i32,
) -> GpsTime {
    GpsTime::from_absolute(
        gps_seconds_from_civil(year, month, day, hour, minute, second) + leap_seconds as f64,
    )
}

/// Decompose absolute GPS seconds into UTC civil fields.
///
/// Returns `(year, month, day, hour, minute, second_of_minute)` where the
/// seconds value includes the fractional part.
pub fn utc_civil_from_gps(t: &GpsTime, leap_seconds: i32) -> (i64, u32, u32, u32, u32, f64) {
    let utc_seconds = t.absolute() - leap_seconds as f64;
    let days = (utc_seconds / 86_400.0).floor() as i64;
    let sod = utc_seconds - days as f64 * 86_400.0;
    let (y, m, d) = civil_from_days(days + GPS_EPOCH_DAYS);
    let hour = (sod / 3600.0).floor() as u32;
    let minute = ((sod - hour as f64 * 3600.0) / 60.0).floor() as u32;
    let second = sod - hour as f64 * 3600.0 - minute as f64 * 60.0;
    (y, m, d, hour, minute, second)
}

/// Format a GPS time as an ISO-8601 UTC string with millisecond precision.
pub fn format_utc(t: &GpsTime, leap_seconds: i32) -> String {
    // Round to the nearest millisecond, then decompose, to avoid "60.000".
    let utc_ms = ((t.absolute() - leap_seconds as f64) * 1000.0).round() as i64;
    let total_seconds = utc_ms.div_euclid(1000);
    let ms = utc_ms.rem_euclid(1000) as u32;
    let days = total_seconds.div_euclid(86_400);
    let sod = total_seconds.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days + GPS_EPOCH_DAYS);
    let hour = sod / 3600;
    let minute = (sod % 3600) / 60;
    let second = sod % 60;
    format!("{y:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}.{ms:03}Z")
}

/// Parsed ISO-8601 UTC timestamp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UtcFields {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: f64,
}

impl UtcFields {
    /// Convert to GPS time, adding the leap-second offset.
    pub fn to_gps(&self, leap_seconds: i32) -> GpsTime {
        from_utc_civil(
            self.year,
            self.month,
            self.day,
            self.hour,
            self.minute,
            self.second,
            leap_seconds,
        )
    }
}

/// Parse `YYYY-MM-DDTHH:MM:SS[.frac]Z` (also accepts a space separator and a
/// numeric `+HH:MM`/`-HH:MM` offset, which is applied as a plain time shift).
pub fn parse_utc(input: &str) -> Result<UtcFields, String> {
    let s = input.trim();
    if s.len() < 19 {
        return Err(format!(
            "invalid timestamp {input:?}: expected YYYY-MM-DDTHH:MM:SSZ"
        ));
    }
    let bytes = s.as_bytes();
    if bytes.get(4) != Some(&b'-') || bytes.get(7) != Some(&b'-') {
        return Err(format!(
            "invalid timestamp {input:?}: expected date YYYY-MM-DD"
        ));
    }
    let year: i64 = s[0..4]
        .parse()
        .map_err(|_| format!("invalid year in {input:?}"))?;
    let month: u32 = s[5..7]
        .parse()
        .map_err(|_| format!("invalid month in {input:?}"))?;
    let day: u32 = s[8..10]
        .parse()
        .map_err(|_| format!("invalid day in {input:?}"))?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err(format!("date out of range in {input:?}"));
    }
    let sep = bytes[10];
    if sep != b'T' && sep != b't' && sep != b' ' {
        return Err(format!(
            "invalid timestamp {input:?}: expected 'T' between date and time"
        ));
    }
    if s.len() < 19 {
        return Err(format!("invalid timestamp {input:?}: missing time"));
    }
    let hour: u32 = s[11..13]
        .parse()
        .map_err(|_| format!("invalid hour in {input:?}"))?;
    let minute: u32 = s[14..16]
        .parse()
        .map_err(|_| format!("invalid minute in {input:?}"))?;
    let second: f64 = s[17..19]
        .parse()
        .map_err(|_| format!("invalid second in {input:?}"))?;
    if hour > 23 || minute > 59 || second >= 61.0 {
        return Err(format!("time out of range in {input:?}"));
    }

    // Optional fractional seconds and zone.
    let mut idx = 19;
    let mut frac = 0.0;
    if s.as_bytes().get(idx) == Some(&b'.') {
        let start = idx + 1;
        let mut end = start;
        while end < s.len() && s.as_bytes()[end].is_ascii_digit() {
            end += 1;
        }
        if end == start {
            return Err(format!("invalid fractional seconds in {input:?}"));
        }
        let digits = &s[start..end];
        let value: f64 = digits
            .parse()
            .map_err(|_| format!("invalid fractional seconds in {input:?}"))?;
        frac = value / 10f64.powi(digits.len() as i32);
        idx = end;
    }
    let second = second + frac;

    let rest = &s[idx..];
    if rest.eq_ignore_ascii_case("z") || rest.is_empty() {
        return Ok(UtcFields {
            year,
            month,
            day,
            hour,
            minute,
            second,
        });
    }
    // Accept +HH:MM / -HH:MM by shifting the civil fields before GPS conversion.
    let sign = match rest.as_bytes()[0] {
        b'+' => 1.0,
        b'-' => -1.0,
        _ => return Err(format!("invalid timezone in {input:?}")),
    };
    let body = &rest[1..];
    if body.len() != 5 || body.as_bytes()[2] != b':' {
        return Err(format!("invalid timezone in {input:?}"));
    }
    let off_h: f64 = body[0..2]
        .parse()
        .map_err(|_| format!("invalid timezone in {input:?}"))?;
    let off_m: f64 = body[3..5]
        .parse()
        .map_err(|_| format!("invalid timezone in {input:?}"))?;
    let offset = sign * (off_h * 3600.0 + off_m * 60.0);
    // Shift the civil representation into UTC.
    let secs = gps_seconds_from_civil(year, month, day, hour, minute, second) - offset;
    let days = (secs / 86_400.0).floor() as i64;
    let sod = secs - days as f64 * 86_400.0;
    let (y, m, d) = civil_from_days(days + GPS_EPOCH_DAYS);
    Ok(UtcFields {
        year: y,
        month: m,
        day: d,
        hour: (sod / 3600.0) as u32,
        minute: ((sod % 3600.0) / 60.0) as u32,
        second: sod % 60.0,
    })
}

/// Convert a UTC timestamp to a GPS time.
pub fn utc_str_to_gps(input: &str, leap_seconds: i32) -> Result<GpsTime, String> {
    Ok(parse_utc(input)?.to_gps(leap_seconds))
}

/// Day of year (1-based) for calendar display.
pub fn day_of_year(year: i64, month: u32, day: u32) -> u32 {
    (days_from_civil(year, month, day) - days_from_civil(year, 1, 1) + 1) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_roundtrip() {
        for &(y, m, d) in &[
            (1980, 1, 6),
            (2000, 2, 29),
            (2022, 1, 1),
            (2026, 11, 23),
            (2050, 12, 31),
        ] {
            let days = days_from_civil(y, m, d);
            assert_eq!(civil_from_days(days), (y, m, d));
        }
    }

    #[test]
    fn gps_epoch_is_zero() {
        let t = from_gps_civil(1980, 1, 6, 0, 0, 0.0);
        assert_eq!(t.week, 0);
        assert_eq!(t.tow, 0.0);
    }

    #[test]
    fn known_week_2022() {
        // 2022-01-01T00:00:00Z is GPS week 2190, TOW 518418 s (18 leap seconds).
        let t = utc_str_to_gps("2022-01-01T00:00:00Z", 18).unwrap();
        assert_eq!(t.week, 2190);
        assert!((t.tow - 518_418.0).abs() < 1e-9);
    }

    #[test]
    fn utc_format_roundtrip() {
        let t = utc_str_to_gps("2022-01-01T00:00:00Z", 18).unwrap();
        assert_eq!(format_utc(&t, 18), "2022-01-01T00:00:00.000Z");
        let t2 = t.add_seconds(0.1);
        assert_eq!(format_utc(&t2, 18), "2022-01-01T00:00:00.100Z");
    }

    #[test]
    fn parse_offsets_and_fractions() {
        let a = parse_utc("2022-01-01T08:00:00.25+08:00").unwrap();
        assert_eq!(a.hour, 0);
        assert!((a.second - 0.25).abs() < 1e-12);
        let b = parse_utc("2022-01-01 00:00:00").unwrap();
        assert_eq!(b.hour, 0);
    }

    #[test]
    fn normalize_negative_tow() {
        let t = GpsTime::new(10, -0.5);
        assert_eq!(t.week, 9);
        assert!((t.tow - 604_799.5).abs() < 1e-9);
    }

    #[test]
    fn day_of_year_boundary() {
        assert_eq!(day_of_year(2022, 1, 1), 1);
        assert_eq!(day_of_year(2022, 12, 31), 365);
        assert_eq!(day_of_year(2020, 12, 31), 366);
    }
}

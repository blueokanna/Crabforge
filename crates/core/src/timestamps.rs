use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tzcraft::{Error, Result, Ticks, Zoned};

// File modification times can precede the epoch, including on Windows.
pub(crate) fn from_system_time(time: SystemTime) -> Ticks {
    Ticks::from_unix_nanos(match time.duration_since(UNIX_EPOCH) {
        Ok(elapsed) => elapsed.as_nanos() as i128,
        Err(before) => -(before.duration().as_nanos() as i128),
    })
}

pub(crate) fn to_system_time(time: Ticks) -> Result<SystemTime> {
    if time >= Ticks::EPOCH {
        return time.to_std_time();
    }
    UNIX_EPOCH
        .checked_sub(Ticks::EPOCH.duration_since(time).to_std()?)
        .ok_or_else(|| Error::out_of_range("system time"))
}

pub(crate) fn now_seconds() -> i64 {
    from_system_time(SystemTime::now())
        .timestamp()
        .unwrap_or(i64::MAX)
}

pub(crate) fn now_nanos() -> i64 {
    let now = from_system_time(SystemTime::now());
    now.timestamp_nanos().unwrap_or(if now < Ticks::EPOCH {
        i64::MIN
    } else {
        i64::MAX
    })
}

pub(crate) fn parse_zoned(value: &str) -> Result<Zoned> {
    // tzcraft also accepts expanded years, compact offsets and offset seconds.
    let bytes = value.as_bytes();
    if bytes.get(4) != Some(&b'-')
        || !matches!(
            bytes,
            [.., b'Z' | b'z'] | [.., b'+' | b'-', _, _, b':', _, _]
        )
    {
        return Err(Error::invalid("RFC 3339 timestamp"));
    }
    // RFC 3339 allows arbitrary precision. Retain the first nine digits.
    if let Some(fraction) = value.get(19..).and_then(|s| s.strip_prefix('.')) {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 9 {
            return Zoned::from_rfc3339(&format!("{}{}", &value[..29], &fraction[digits..]));
        }
    }
    Zoned::from_rfc3339(value)
}

pub(crate) fn parse_rfc3339(value: &str) -> Result<Ticks> {
    parse_zoned(value).map(Zoned::ticks)
}

pub(crate) fn rfc3339(time: Ticks) -> Result<String> {
    // Ticks can render expanded years and raw nanoseconds outside the civil range.
    if !(0..=9999).contains(&time.date_utc()?.year()) {
        return Err(Error::out_of_range("RFC 3339 year"));
    }
    Ok(time.to_string())
}

pub(crate) fn http_date(time: Ticks) -> Result<String> {
    let date = time.format("%a, %d %b %Y %H:%M:%S GMT")?;
    if date.len() != 29 {
        return Err(Error::out_of_range("HTTP year"));
    }
    Ok(date)
}

pub(crate) fn retry_after_value(value: &str) -> Duration {
    let value = value.trim();
    if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
        return Duration::from_secs(value.parse().unwrap_or(u64::MAX));
    }
    Ticks::from_rfc2822(value)
        .and_then(|date| date.duration_since(Ticks::now()?).to_std())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_after_accepts_gmt_and_ignores_expired_or_invalid_dates() -> Result<()> {
        let future = Ticks::now()?.checked_add(tzcraft::Duration::hours(1))?;
        let delay = retry_after_value(&http_date(future)?);
        assert!((3590..=3600).contains(&delay.as_secs()));
        assert_eq!(
            retry_after_value("Sun, 06 Nov 1994 08:49:37 GMT"),
            Duration::ZERO
        );
        assert_eq!(retry_after_value("not a date"), Duration::ZERO);
        Ok(())
    }

    #[test]
    fn file_times_round_trip_before_the_epoch() -> Result<()> {
        let before = UNIX_EPOCH - Duration::from_nanos(100);
        let ticks = from_system_time(before);
        assert_eq!(ticks.timestamp()?, -1);
        assert_eq!(rfc3339(ticks)?, "1969-12-31T23:59:59.9999999Z");
        assert_eq!(
            to_system_time(parse_rfc3339("1970-01-01T05:29:59.9999999+05:30")?)?,
            before
        );
        Ok(())
    }

    #[test]
    fn wire_dates_require_four_digit_years_and_minute_offsets() -> Result<()> {
        let instant = parse_rfc3339("1969-12-31T23:30:00.1234567891-00:30")?;
        assert_eq!(rfc3339(instant)?, "1970-01-01T00:00:00.123456789Z");
        for invalid in [
            "+2026-01-01T00:00:00Z",
            "2026-01-01T00:00:00+08",
            "2026-01-01T00:00:00+0800",
            "2026-01-01T00:00:00-08:00:30",
            "2026-01-01T00:00:00+00:60",
            "2026-01-01T00:00:00.123456789éZ",
        ] {
            assert!(parse_rfc3339(invalid).is_err(), "{invalid}");
        }
        assert!(rfc3339(parse_rfc3339("9999-12-31T23:59:59-00:01")?).is_err());
        assert!(rfc3339(Ticks::MAX).is_err());
        Ok(())
    }

    #[test]
    fn http_date_uses_utc_english_names_and_zero_padding() -> Result<()> {
        let at = parse_rfc3339("1994-11-06T03:49:37.5-05:00")?;
        assert_eq!(http_date(at)?, "Sun, 06 Nov 1994 08:49:37 GMT");
        Ok(())
    }
}

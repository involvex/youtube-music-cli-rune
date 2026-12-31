//! UTC ISO-8601 timestamps shared with the TypeScript app (`Date#toISOString`).

use serde::Deserialize;
use serde::de::Deserializer;
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

/// Current UTC time as `YYYY-MM-DDTHH:mm:ss.sssZ`.
pub fn now_iso() -> String {
    iso_from_millis(now_millis())
}

pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// UTC calendar year for an epoch-millisecond instant.
pub fn utc_year_from_millis(ms: i64) -> i32 {
    let days = ms.div_euclid(86_400_000);
    civil_from_days(days).0
}

/// Current UTC calendar year.
pub fn current_utc_year() -> i32 {
    utc_year_from_millis(now_millis())
}

/// Format epoch milliseconds as a UTC ISO-8601 timestamp with millisecond precision.
pub fn iso_from_millis(ms: i64) -> String {
    let (days, tod_ms) = if ms >= 0 {
        (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000))
    } else {
        let days = ms.div_euclid(86_400_000);
        let tod = ms.rem_euclid(86_400_000);
        (days, tod)
    };
    let (year, month, day) = civil_from_days(days);
    let secs = tod_ms / 1000;
    let millis = tod_ms % 1000;
    let hour = secs / 3600;
    let minute = (secs % 3600) / 60;
    let second = secs % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

/// Parse ISO-8601, epoch seconds, or epoch milliseconds into epoch milliseconds.
pub fn parse_timestamp_ms(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if looks_like_iso(trimmed) {
        return parse_iso_ms(trimmed);
    }
    parse_epoch_ms(trimmed)
}

/// Normalize any accepted timestamp form to canonical ISO-8601 UTC.
pub fn normalize_timestamp(raw: &str) -> Option<String> {
    parse_timestamp_ms(raw).map(iso_from_millis)
}

pub fn normalize_timestamp_value(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => {
            if looks_like_iso(s.trim()) {
                // Keep already-ISO strings; still rewrite if they fail to parse.
                parse_iso_ms(s.trim()).map(|_| s.trim().to_string())
            } else {
                normalize_timestamp(s)
            }
        }
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(iso_from_millis(epoch_number_to_millis(i)))
            } else if let Some(u) = n.as_u64() {
                Some(iso_from_millis(epoch_number_to_millis(u as i64)))
            } else {
                n.as_f64()
                    .map(|f| iso_from_millis(epoch_number_to_millis(f as i64)))
            }
        }
        _ => None,
    }
}

pub fn deserialize_timestamp<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(normalize_or_keep(&value))
}

pub fn deserialize_opt_timestamp<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        None | Some(Value::Null) => None,
        Some(other) => {
            let normalized = normalize_or_keep(&other);
            if normalized.is_empty() {
                None
            } else {
                Some(normalized)
            }
        }
    })
}

fn normalize_or_keep(value: &Value) -> String {
    if let Some(iso) = normalize_timestamp_value(value) {
        return iso;
    }
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn looks_like_iso(raw: &str) -> bool {
    raw.len() >= 19 && raw.as_bytes().get(4) == Some(&b'-') && raw.contains('T')
}

fn parse_epoch_ms(raw: &str) -> Option<i64> {
    if raw
        .chars()
        .all(|c| c.is_ascii_digit() || c == '-' || c == '.')
    {
        if let Ok(n) = raw.parse::<i64>() {
            return Some(epoch_number_to_millis(n));
        }
        if let Ok(f) = raw.parse::<f64>() {
            return Some(epoch_number_to_millis(f as i64));
        }
    }
    None
}

fn epoch_number_to_millis(n: i64) -> i64 {
    // Values at/above 1e12 are treated as milliseconds (year 2001+);
    // smaller magnitudes are Unix seconds.
    if n.abs() >= 1_000_000_000_000 {
        n
    } else {
        n.saturating_mul(1000)
    }
}

fn parse_iso_ms(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if trimmed.len() < 19 {
        return None;
    }
    let date = trimmed.get(..10)?;
    let time = trimmed.get(11..19)?;
    let mut parts = date.split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    let mut t = time.split(':');
    let hour: i64 = t.next()?.parse().ok()?;
    let minute: i64 = t.next()?.parse().ok()?;
    let second: i64 = t.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut millis = 0i64;
    let rest = trimmed.get(19..).unwrap_or("");
    if let Some(frac) = rest.strip_prefix('.') {
        let digits: String = frac.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            let padded = format!("{digits:0<3}");
            millis = padded.get(..3)?.parse().ok()?;
        }
    }
    let days = days_from_civil(year, month, day);
    Some(days * 86_400_000 + hour * 3_600_000 + minute * 60_000 + second * 1000 + millis)
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year } as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp as u64 + 2) / 5 + day as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i64 - 719468
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[test]
    fn formats_known_instants() {
        assert_eq!(iso_from_millis(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_from_millis(1), "1970-01-01T00:00:00.001Z");
        assert_eq!(iso_from_millis(999), "1970-01-01T00:00:00.999Z");
        // 2026-07-26T03:52:45.931Z
        let ms = parse_iso_ms("2026-07-26T03:52:45.931Z").expect("iso");
        assert_eq!(iso_from_millis(ms), "2026-07-26T03:52:45.931Z");
    }

    #[test]
    fn parses_iso_seconds_and_millis() {
        assert_eq!(
            parse_timestamp_ms("2026-07-26T03:52:45.931Z"),
            parse_iso_ms("2026-07-26T03:52:45.931Z")
        );
        assert_eq!(parse_timestamp_ms("1798654487"), Some(1_798_654_487_000));
        assert_eq!(parse_timestamp_ms("1798654487000"), Some(1_798_654_487_000));
        assert_eq!(
            normalize_timestamp("1798654487").as_deref(),
            Some(iso_from_millis(1_798_654_487_000).as_str())
        );
    }

    #[test]
    fn numeric_json_normalizes_to_iso() {
        let value = Value::Number(1_798_654_487i64.into());
        let iso = normalize_timestamp_value(&value).expect("iso");
        assert!(iso.ends_with('Z'));
        assert!(iso.contains('T'));
        let from_str = normalize_timestamp_value(&Value::String("1798654487".into())).unwrap();
        assert_eq!(iso, from_str);
    }

    #[derive(Deserialize)]
    struct Stamp {
        #[serde(deserialize_with = "deserialize_timestamp")]
        played_at: String,
    }

    #[test]
    fn deserialize_accepts_iso_and_epoch_string() {
        let iso: Stamp =
            serde_json::from_str(r#"{"played_at":"2026-07-26T03:52:45.931Z"}"#).unwrap();
        assert_eq!(iso.played_at, "2026-07-26T03:52:45.931Z");
        let epoch: Stamp = serde_json::from_str(r#"{"played_at":"1798654487"}"#).unwrap();
        assert_eq!(epoch.played_at, iso_from_millis(1_798_654_487_000));
        let number: Stamp = serde_json::from_str(r#"{"played_at":1798654487}"#).unwrap();
        assert_eq!(number.played_at, epoch.played_at);
    }
}

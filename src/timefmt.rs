//! Parsing and formatting of human-friendly times and file sizes.

/// Parse a time such as `90`, `90s`, `1:05`, `00:01:05.5`, `1m30s`, `1.5m`, `500ms`, `1h2m3s`.
/// Returns seconds.
pub fn parse_time(input: &str) -> Result<f64, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err("empty time".into());
    }
    let value = if s.contains(':') { parse_clock(s)? } else { parse_units(s)? };
    if !value.is_finite() || value < 0.0 {
        return Err(format!("invalid time '{input}'"));
    }
    Ok(value)
}

fn parse_clock(s: &str) -> Result<f64, String> {
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() > 3 || parts.iter().any(|p| p.is_empty()) {
        return Err(format!("invalid time '{s}' (use h:mm:ss, m:ss or seconds)"));
    }
    let mut total = 0.0;
    let last = parts.len() - 1;
    for (i, p) in parts.iter().enumerate() {
        if !p.chars().all(|c| c.is_ascii_digit() || c == '.') {
            return Err(format!("invalid time '{s}'"));
        }
        let v: f64 = if i == last {
            p.parse().map_err(|_| format!("invalid seconds '{p}' in '{s}'"))?
        } else {
            p.parse::<u64>().map_err(|_| format!("invalid number '{p}' in '{s}'"))? as f64
        };
        // Only the leading field may exceed 59 (e.g. 90:00 = 90 minutes).
        if i > 0 && v >= 60.0 {
            return Err(format!("'{p}' must be below 60 in '{s}'"));
        }
        total = total * 60.0 + v;
    }
    Ok(total)
}

fn parse_units(s: &str) -> Result<f64, String> {
    let lower = s.to_ascii_lowercase();
    let mut chars = lower.chars().peekable();
    let mut total = 0.0;
    let mut any = false;
    while chars.peek().is_some() {
        let mut num = String::new();
        while let Some(&c) = chars.peek() {
            if c.is_ascii_digit() || c == '.' {
                num.push(c);
                chars.next();
            } else {
                break;
            }
        }
        let mut unit = String::new();
        while let Some(&c) = chars.peek() {
            if c.is_ascii_alphabetic() {
                unit.push(c);
                chars.next();
            } else if c == ' ' {
                chars.next();
            } else {
                break;
            }
        }
        if num.is_empty() {
            return Err(format!("invalid time '{s}'"));
        }
        let v: f64 = num.parse().map_err(|_| format!("invalid number '{num}' in '{s}'"))?;
        let mult = match unit.as_str() {
            "" | "s" | "sec" | "secs" => 1.0,
            "ms" => 0.001,
            "m" | "min" | "mins" => 60.0,
            "h" | "hr" | "hrs" => 3600.0,
            other => return Err(format!("unknown time unit '{other}' in '{s}'")),
        };
        total += v * mult;
        any = true;
    }
    if !any {
        return Err(format!("invalid time '{s}'"));
    }
    Ok(total)
}

/// Seconds as a plain number for ffmpeg arguments (millisecond precision).
pub fn ff_time(secs: f64) -> String {
    let s = format!("{:.3}", secs.max(0.0));
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() { "0".into() } else { s.to_string() }
}

/// Human display: `m:ss.mmm` or `h:mm:ss.mmm`.
pub fn human_time(secs: f64) -> String {
    let ms_total = (secs.max(0.0) * 1000.0).round() as u64;
    let ms = ms_total % 1000;
    let s = (ms_total / 1000) % 60;
    let m = (ms_total / 60_000) % 60;
    let h = ms_total / 3_600_000;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}.{ms:03}")
    } else {
        format!("{m}:{s:02}.{ms:03}")
    }
}

/// Parse a size like `25MB`, `8MiB`, `500k`, `1.5GB`. A bare number means megabytes.
pub fn parse_size(input: &str) -> Result<u64, String> {
    let s = input.trim().to_ascii_lowercase().replace(' ', "");
    let split = s.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(s.len());
    let (num, unit) = s.split_at(split);
    let v: f64 = num.parse().map_err(|_| format!("invalid size '{input}'"))?;
    let mult: f64 = match unit {
        "" | "m" | "mb" => 1e6,
        "b" => 1.0,
        "k" | "kb" => 1e3,
        "kib" => 1024.0,
        "mib" => 1024.0 * 1024.0,
        "g" | "gb" => 1e9,
        "gib" => 1024.0 * 1024.0 * 1024.0,
        other => return Err(format!("unknown size unit '{other}' in '{input}'")),
    };
    let bytes = v * mult;
    if bytes < 1.0 || !bytes.is_finite() {
        return Err(format!("invalid size '{input}'"));
    }
    Ok(bytes as u64)
}

/// Human-readable byte size (decimal units).
pub fn human_size(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e9 {
        format!("{:.2} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.2} MB", b / 1e6)
    } else if b >= 1e3 {
        format!("{:.1} KB", b / 1e3)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_many_time_formats() {
        assert_eq!(parse_time("90").unwrap(), 90.0);
        assert_eq!(parse_time("90s").unwrap(), 90.0);
        assert_eq!(parse_time("1:05").unwrap(), 65.0);
        assert_eq!(parse_time("00:01:05.5").unwrap(), 65.5);
        assert_eq!(parse_time("1:00:00").unwrap(), 3600.0);
        assert_eq!(parse_time("90:00").unwrap(), 5400.0);
        assert_eq!(parse_time("1m30s").unwrap(), 90.0);
        assert_eq!(parse_time("1m30").unwrap(), 90.0);
        assert_eq!(parse_time("1.5m").unwrap(), 90.0);
        assert_eq!(parse_time("500ms").unwrap(), 0.5);
        assert_eq!(parse_time("1h2m3.5s").unwrap(), 3723.5);
        assert_eq!(parse_time(" 2.25 ").unwrap(), 2.25);
    }

    #[test]
    fn rejects_bad_times() {
        for bad in ["", "abc", "1:", ":30", "1:75", "1:2:3:4", "5x", "-3", "1:-5"] {
            assert!(parse_time(bad).is_err(), "should reject {bad:?}");
        }
    }

    #[test]
    fn formats_times() {
        assert_eq!(ff_time(65.5), "65.5");
        assert_eq!(ff_time(3.0), "3");
        assert_eq!(ff_time(0.0), "0");
        assert_eq!(ff_time(1.23456), "1.235");
        assert_eq!(human_time(65.5), "1:05.500");
        assert_eq!(human_time(3723.25), "1:02:03.250");
    }

    #[test]
    fn parses_sizes() {
        assert_eq!(parse_size("25MB").unwrap(), 25_000_000);
        assert_eq!(parse_size("25").unwrap(), 25_000_000);
        assert_eq!(parse_size("8MiB").unwrap(), 8 * 1024 * 1024);
        assert_eq!(parse_size("500k").unwrap(), 500_000);
        assert_eq!(parse_size("1.5 GB").unwrap(), 1_500_000_000);
        assert!(parse_size("ten").is_err());
        assert!(parse_size("5 parsecs").is_err());
        assert_eq!(human_size(2_500_000), "2.50 MB");
    }
}

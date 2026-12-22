use super::*;
pub(super) fn epoch_day_at(secs: i64, offset: i64) -> i64 {
    (secs + offset).div_euclid(86400)
}
pub(super) fn today_epoch_day() -> i64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let offset = LOCAL_TZ_OFFSET_SECS.load(Ordering::Relaxed);
    epoch_day_at(secs, offset)
}

pub(super) fn local_time_label() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let offset = LOCAL_TZ_OFFSET_SECS.load(Ordering::Relaxed);
    let sec_of_day = (secs + offset).rem_euclid(86_400);
    let h24 = sec_of_day / 3600;
    let mm = (sec_of_day % 3600) / 60;
    let (h12, ampm) = match h24 {
        0 => (12, "am"),
        1..=11 => (h24, "am"),
        12 => (12, "pm"),
        _ => (h24 - 12, "pm"),
    };
    format!("{h12}:{mm:02} {ampm}")
}

pub(super) fn local_minutes() -> i32 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let offset = LOCAL_TZ_OFFSET_SECS.load(Ordering::Relaxed);
    let sec_of_day = (secs + offset).rem_euclid(86_400);
    (sec_of_day / 60) as i32
}

pub(super) fn format_12h_label(hhmm: &str) -> String {
    if let Some((hh, mm)) = hhmm.split_once(':') {
        if let (Ok(h24), Ok(m)) = (hh.trim().parse::<i32>(), mm.trim().parse::<i32>()) {
            let h24 = h24.clamp(0, 23);
            let m = m.clamp(0, 59);
            let (h12, ampm) = match h24 {
                0 => (12, "am"),
                1..=11 => (h24, "am"),
                12 => (12, "pm"),
                _ => (h24 - 12, "pm"),
            };
            return format!("{h12}:{m:02}\n{ampm}");
        }
    }
    hhmm.to_string()
}

pub(super) fn format_12h_inline(hhmm: &str) -> String {
    if let Some((hh, mm)) = hhmm.split_once(':') {
        if let (Ok(h24), Ok(m)) = (hh.trim().parse::<i32>(), mm.trim().parse::<i32>()) {
            let h24 = h24.clamp(0, 23);
            let m = m.clamp(0, 59);
            let (h12, ampm) = match h24 {
                0 => (12, "am"),
                1..=11 => (h24, "am"),
                12 => (12, "pm"),
                _ => (h24 - 12, "pm"),
            };
            return format!("{h12}:{m:02} {ampm}");
        }
    }
    "Any time".to_string()
}

pub(super) fn sanitize_custom_time(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some((hh, mm)) = trimmed.split_once(':') {
        let hh = hh.trim();
        let mm = mm.trim();
        if !hh.is_empty()
            && !mm.is_empty()
            && hh.bytes().all(|b| b.is_ascii_digit())
            && mm.bytes().all(|b| b.is_ascii_digit())
        {
            if let (Ok(h), Ok(m)) = (hh.parse::<i32>(), mm.parse::<i32>()) {
                if (0..=23).contains(&h) && (0..=59).contains(&m) {
                    return format!("{h:02}:{m:02}");
                }
            }
        }
    }
    String::new()
}

pub(super) fn parse_24h_to_12h(hhmm: &str) -> (i32, i32, bool) {
    if let Some((hh, mm)) = hhmm.split_once(':') {
        if let (Ok(h24), Ok(m)) = (hh.trim().parse::<i32>(), mm.trim().parse::<i32>()) {
            let h24 = h24.clamp(0, 23);
            let m = m.clamp(0, 59);
            let is_pm = h24 >= 12;
            let h12 = match h24 {
                0 => 12,
                1..=12 => h24,
                _ => h24 - 12,
            };
            return (h12, m, is_pm);
        }
    }
    (7, 0, false)
}

pub(super) fn format_12h_to_24h(hour12: i32, minute: i32, is_pm: bool) -> String {
    let h12 = hour12.clamp(1, 12);
    let m = minute.clamp(0, 59);
    let h24 = match (h12, is_pm) {
        (12, false) => 0,
        (12, true) => 12,
        (h, false) => h,
        (h, true) => h + 12,
    };
    format!("{h24:02}:{m:02}")
}

pub(super) fn format_epoch_day_parts(days: i64) -> (i64, u64, u64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

pub(super) fn format_epoch_day(days: i64) -> String {
    let (y, m, d) = format_epoch_day_parts(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Howard Hinnant's days_from_civil: converts (year, month 1..=12, day 1..=31) to epoch day.
pub(super) fn days_from_civil(y: i64, m: u64, d: u64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64; // [0, 399]
    let mp = if m > 2 { m - 3 } else { m + 9 }; // [0, 11]
    let doy = (153 * mp + 2) / 5 + d - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146_097 + doe as i64 - 719_468
}

pub(super) fn is_leap_year(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub(super) fn days_in_month(y: i64, m: u64) -> u64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(y) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Monday = 0 .. Sunday = 6
pub(super) fn weekday_mon_index(days: i64) -> usize {
    (days + 3).rem_euclid(7) as usize
}

pub(super) fn day_initial(days: i64) -> &'static str {
    // 1970-01-01 was Thursday (4)
    match (days + 4).rem_euclid(7) {
        0 => "S",
        1 => "M",
        2 => "T",
        3 => "W",
        4 => "T",
        5 => "F",
        _ => "S",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_custom_time_rejects_signs_and_invalid_values() {
        assert_eq!(sanitize_custom_time("7:5"), "07:05");
        assert_eq!(sanitize_custom_time("07:05"), "07:05");
        assert_eq!(sanitize_custom_time("+7:+5"), "");
        assert_eq!(sanitize_custom_time("-1:00"), "");
        assert_eq!(sanitize_custom_time("24:00"), "");
        assert_eq!(sanitize_custom_time("12:60"), "");
    }
}

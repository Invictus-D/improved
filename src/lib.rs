use slint::{ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Device UTC offset in seconds (updated from Android Java at startup; defaults to IST +05:30).
static LOCAL_TZ_OFFSET_SECS: AtomicI64 = AtomicI64::new(19_800);

slint::include_modules!();

const CATEGORIES: [&str; 5] = ["HEALTH", "STUDY", "WORK", "MIND", "GENERAL"];
const SLOTS: [&str; 4] = ["MORNING", "AFTERNOON", "EVENING", "ANYTIME"];
const FREQS: [&str; 4] = ["DAILY", "WEEKDAYS", "3X / WK", "CUSTOM"];

#[derive(Clone, Debug)]
struct Habit {
    id: i32,
    title: String,
    category: i32,       // 0..=4
    slot: i32,           // 0..=3
    custom_time: String, // e.g. "06:30" or "" (falls back to slot default)
    freq: i32,           // 0=Daily, 1=Weekdays, 2=3x/wk, 3=Custom days bitmask
    days_mask: u8,       // bit 0=Mon .. bit 6=Sun (used when freq == 3; default 127)
    target: i32,         // taps required per day (1 for normal habits, 4 for Drink Water 4L)
    custom_icon: i32,    // -1 = Auto keyword match, 0..=8 = manual icon/color override
    sort_order: i32,     // manual order tie-breaker for same time slot
    /// Maps UTC/IST epoch day -> completed tap count for that day.
    progress: BTreeMap<i64, i32>,
    /// Epoch days marked as Skipped / Rest day (does not break streak).
    skipped: BTreeSet<i64>,
}

impl Habit {
    fn count_on(&self, day: i64) -> i32 {
        self.progress.get(&day).copied().unwrap_or(0)
    }

    fn is_skipped_on(&self, day: i64) -> bool {
        self.skipped.contains(&day)
    }

    fn is_completed_today(&self, day: i64) -> bool {
        self.count_on(day) >= self.target.max(1)
    }

    fn is_due_on(&self, day: i64) -> bool {
        if self.is_skipped_on(day) {
            return false;
        }
        match self.freq {
            1 => weekday_mon_index(day) < 5, // Weekdays only (Mon..Fri)
            3 => (self.days_mask & (1u8 << weekday_mon_index(day))) != 0,
            _ => true,
        }
    }

    #[cfg(test)]
    fn current_streak(&self, today: i64) -> i32 {
        self.current_streak_with_freeze(today, true)
    }

    fn current_streak_with_freeze(&self, today: i64, freeze_enabled: bool) -> i32 {
        let week_has_three = |day: i64| -> bool {
            let w_start = day - weekday_mon_index(day) as i64;
            (0..7).filter(|i| self.is_completed_today(w_start + i)).count() >= 3
        };
        let mut used_freezes: BTreeSet<(i64, u64)> = BTreeSet::new();
        let mut cursor = if self.is_completed_today(today) {
            today
        } else if self.is_completed_today(today - 1)
            || !self.is_due_on(today - 1)
            || (self.freq == 2 && week_has_three(today - 1))
        {
            today - 1
        } else {
            return 0;
        };
        let mut count = 0;
        let mut skipped = 0;
        while skipped < 365 {
            if self.is_completed_today(cursor) {
                count += 1;
                cursor -= 1;
                skipped += 1;
            } else if !self.is_due_on(cursor) {
                // Rest day for Weekdays habit or manually skipped day does not break streak
                cursor -= 1;
                skipped += 1;
            } else if self.freq == 2 && week_has_three(cursor) {
                // 3x/week: allow skipping rest days as long as the calendar week has >= 3 check-ins
                cursor -= 1;
                skipped += 1;
            } else if freeze_enabled {
                // Streak freeze: 1 free missed due day per calendar month doesn't break streak
                let (y, m, _) = format_epoch_day_parts(cursor);
                if used_freezes.insert((y, m)) {
                    cursor -= 1;
                    skipped += 1;
                } else {
                    break;
                }
            } else {
                break;
            }
        }
        count
    }

    fn longest_streak_in_range(&self, start_day: i64, end_day: i64) -> i32 {
        let mut best = 0;
        let mut cur = 0;
        for d in start_day..=end_day {
            if self.is_completed_today(d) {
                cur += 1;
                if cur > best {
                    best = cur;
                }
            } else if self.is_due_on(d) {
                cur = 0;
            }
        }
        best
    }

    fn total_checkins(&self) -> usize {
        self.progress
            .values()
            .filter(|&&c| c >= self.target.max(1))
            .count()
    }

    fn safe_target_i32(&self) -> i32 {
        self.target.max(1)
    }
}

const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June",
    "July", "August", "September", "October", "November", "December",
];

const MONTHS_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun",
    "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

const WEEKDAYS_SHORT: [&str; 7] = [
    "Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun",
];

#[derive(Clone, Debug)]
struct ExtraPrefs {
    user_name: String,
    default_tab: i32,
    week_start_sun: bool,
    show_search: bool,
    streak_freeze: bool,
    quiet_hours_enabled: bool,
    quiet_start_hour: i32,
    quiet_end_hour: i32,
    daily_summary_enabled: bool,
    daily_summary_hour: i32,
}

impl Default for ExtraPrefs {
    fn default() -> Self {
        Self {
            user_name: String::new(),
            default_tab: 0,
            week_start_sun: false,
            show_search: true,
            streak_freeze: true,
            quiet_hours_enabled: false,
            quiet_start_hour: 22,
            quiet_end_hour: 6,
            daily_summary_enabled: false,
            daily_summary_hour: 21,
        }
    }
}

struct AppState {
    habits: Vec<Habit>,
    next_id: i32,
    active_filter: i32,   // 0=All, 1=Pending, 2=Done
    category_filter: i32, // -1=All, 0..=4
    search_query: String,
    dark_mode: bool,
    group_by_slot: bool,
    heatmap_expanded: bool,
    graph_days: i32, // 7, 14, 30, or 0 (All)
    selected_day: i64,
    last_today: i64,
    selected_cal_day: i64, // day tapped in Stats calendar (0 = none)
    note_edit_day: i64,    // day currently being edited in Daily Note sheet (0 = selected_day)
    cal_year: i64,
    cal_month: u64, // 1..=12
    /// Intentionally in-memory queue (up to 5 recent deletes) for the 5s undo toast.
    last_deleted: Vec<(usize, Habit)>,
    /// Lazy Stats cache flag: avoids recomputing heatmap/bars/insights on every Timeline tap.
    stats_dirty: bool,
    /// Daily mood (0=none, 1=Low, 2=Okay, 3=Good, 4=Great) & 1-line note per epoch day.
    daily_notes: BTreeMap<i64, (i32, String)>,
    /// User preferences persisted in `#PREFS` / `#PREFS2` / `#NAME`.
    haptics_enabled: bool,
    reminders_enabled: bool,
    water_reminders_enabled: bool,
    show_streaks: bool,
    show_daily_note: bool,
    onboarding_done: bool,
    extra: ExtraPrefs,
    last_backup_label: String,
    last_disk_mtime: Option<SystemTime>,
    new_days_mask: u8,
    edit_days_mask: u8,
    save_path: Option<PathBuf>,
    toast_timer: Option<Timer>,
    backup_timer: Option<Timer>,
    milestone_timer: Option<Timer>,
    input_error_timer: Option<Timer>,
    #[cfg(target_os = "android")]
    android_app: Option<slint::android::AndroidApp>,
}

fn today_epoch_day() -> i64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let offset = LOCAL_TZ_OFFSET_SECS.load(Ordering::Relaxed);
    (secs + offset).div_euclid(86_400)
}

fn current_time_ist() -> String {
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

fn current_minutes_ist() -> i32 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let offset = LOCAL_TZ_OFFSET_SECS.load(Ordering::Relaxed);
    let sec_of_day = (secs + offset).rem_euclid(86_400);
    (sec_of_day / 60) as i32
}

fn format_12h_label(hhmm: &str) -> String {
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

fn format_12h_inline(hhmm: &str) -> String {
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

fn sanitize_custom_time(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some((hh, mm)) = trimmed.split_once(':') {
        if let (Ok(h), Ok(m)) = (hh.trim().parse::<i32>(), mm.trim().parse::<i32>()) {
            if (0..=23).contains(&h) && (0..=59).contains(&m) {
                return format!("{h:02}:{m:02}");
            }
        }
    }
    eprintln!("Invalid custom_time '{trimmed}' ignored (expected HH:MM)");
    String::new()
}

fn parse_24h_to_12h(hhmm: &str) -> (i32, i32, bool) {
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
    if !hhmm.trim().is_empty() {
        eprintln!("parse_24h_to_12h: invalid time '{hhmm}', defaulting picker to 7:00 AM");
    }
    (7, 0, false)
}

fn format_12h_to_24h(hour12: i32, minute: i32, is_pm: bool) -> String {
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

fn format_epoch_day_parts(days: i64) -> (i64, u64, u64) {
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

fn format_epoch_day(days: i64) -> String {
    let (y, m, d) = format_epoch_day_parts(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Howard Hinnant's days_from_civil: converts (year, month 1..=12, day 1..=31) to epoch day.
fn days_from_civil(y: i64, m: u64, d: u64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64; // [0, 399]
    let mp = if m > 2 { m - 3 } else { m + 9 }; // [0, 11]
    let doy = (153 * mp + 2) / 5 + d - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146_097 + doe as i64 - 719_468
}

fn is_leap_year(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: u64) -> u64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if is_leap_year(y) { 29 } else { 28 },
        _ => 30,
    }
}

/// Monday = 0 .. Sunday = 6
fn weekday_mon_index(days: i64) -> usize {
    (days + 3).rem_euclid(7) as usize
}

fn day_initial(days: i64) -> &'static str {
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

/// Single shared percentage rounding helper used by the Hero gauge,
/// Daily bar graph, and Calendar thresholds (e.g. 11/14 = 78.57% -> 79%).
fn calc_percent(done: i32, total: i32) -> i32 {
    if total <= 0 || done <= 0 {
        return 0;
    }
    ((done as f64 * 100.0) / total as f64)
        .round()
        .clamp(0.0, 100.0) as i32
}

/// Shared status color level: 0 = no data / neutral / future, 1 = low green (1-49%),
/// 2 = medium green (50-79%), 3 = bright green (80%+).
fn status_level(percent: i32, has_due: bool) -> i32 {
    if !has_due || percent <= 0 {
        0
    } else if percent >= 80 {
        3 // High green
    } else if percent >= 50 {
        2 // Medium green
    } else {
        1 // Low green
    }
}

/// Builds a clockwise SVG arc path starting at 12 o'clock for a 36x36 viewBox
/// centered at (18, 18) with radius 15 (used by multi-step habit rings like 3/4 Water).
fn build_step_ring_path(done: i32, target: i32) -> String {
    if target <= 1 || done <= 0 {
        return String::new();
    }
    let ratio = (done as f32 / target as f32).clamp(0.0, 1.0);
    if ratio >= 0.999 {
        return "M 18 3 A 15 15 0 1 1 17.99 3".to_string();
    }
    let cx = 18.0_f32;
    let cy = 18.0_f32;
    let r = 15.0_f32;
    let x1 = cx;
    let y1 = cy - r; // 12 o'clock (-90 deg)
    let angle = (-90.0_f32 + ratio * 360.0_f32).to_radians();
    let x2 = cx + r * angle.cos();
    let y2 = cy + r * angle.sin();
    let large_arc = if ratio > 0.5 { 1 } else { 0 };
    format!("M {x1:.2} {y1:.2} A {r:.2} {r:.2} 0 {large_arc} 1 {x2:.2} {y2:.2}")
}

/// Formats an epoch day like "Sun, 13 Dec".
fn format_short_date(day: i64) -> String {
    let (_, m, d) = format_epoch_day_parts(day);
    let wd = WEEKDAYS_SHORT
        .get(weekday_mon_index(day))
        .copied()
        .unwrap_or("Day");
    let mo = MONTHS_SHORT
        .get(m.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("Mon");
    format!("{wd}, {d} {mo}")
}

/// Parses a `YYYY-MM-DD` string into an epoch day.
fn parse_epoch_day(date_str: &str) -> Option<i64> {
    let mut parts = date_str.split('-');
    let (Some(ys), Some(ms), Some(ds)) = (parts.next(), parts.next(), parts.next()) else {
        return None;
    };
    let (Ok(y), Ok(m), Ok(d)) = (ys.parse::<i64>(), ms.parse::<u64>(), ds.parse::<u64>()) else {
        return None;
    };
    Some(days_from_civil(y, m, d))
}

fn mood_name(m: i32) -> &'static str {
    match m {
        1 => "Low",
        2 => "Okay",
        3 => "Good",
        4 => "Great",
        _ => "No mood",
    }
}

/// Builds an SVG arc path for a large 180-degree half-ring gauge
/// in a 280x156 viewBox centered at (140, 136) with radius 110.
fn build_ring_path(completed: i32, total: i32) -> String {
    if total <= 0 || completed <= 0 {
        return String::new();
    }
    let ratio = (completed as f32 / total as f32).clamp(0.0, 1.0);
    let cx = 140.0_f32;
    let cy = 136.0_f32;
    let r = 110.0_f32;
    let x1 = cx - r; // 180 deg (left end)
    let y1 = cy;
    let end_rad = (180.0_f32 + ratio * 180.0_f32).to_radians();
    let x2 = cx + r * end_rad.cos();
    let y2 = cy + r * end_rad.sin();
    format!("M {x1:.2} {y1:.2} A {r:.2} {r:.2} 0 0 1 {x2:.2} {y2:.2}")
}

fn escape_field(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "")
}

fn unescape_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(target_os = "android")]
fn share_stats_text(app: Option<&slint::android::AndroidApp>, text: &str) {
    let Some(app) = app else { return };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        env.with_local_frame(8, |env| -> jni::errors::Result<()> {
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let jtext = env.new_string(text)?;
            let _ = env.call_method(
                &activity,
                jni::jni_str!("shareStatsReport"),
                jni::jni_sig!("(Ljava/lang/String;)V"),
                &[jni::objects::JValue::Object(&jtext)],
            );
            std::mem::forget(activity);
            Ok(())
        })
    });
}

#[cfg(not(target_os = "android"))]
fn share_stats_text(_: Option<&()>, _: &str) {}

#[cfg(target_os = "android")]
fn call_void_method(app: Option<&slint::android::AndroidApp>, method: &str) {
    let Some(app) = app else { return };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        env.with_local_frame(4, |env| -> jni::errors::Result<()> {
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let jmethod = match method {
                "exportBackupTsv" => jni::jni_str!("exportBackupTsv"),
                "shareBackupTsv" => jni::jni_str!("shareBackupTsv"),
                "backupNow" => jni::jni_str!("backupNow"),
                "requestNotificationPermissionDelayed" => {
                    jni::jni_str!("requestNotificationPermissionDelayed")
                }
                _ => jni::jni_str!("importBackupTsv"),
            };
            let _ = env.call_method(&activity, jmethod, jni::jni_sig!("()V"), &[]);
            std::mem::forget(activity);
            Ok(())
        })
    });
}

#[cfg(not(target_os = "android"))]
fn call_void_method(_: Option<&()>, _: &str) {}

#[cfg(target_os = "android")]
fn set_android_reminder_flag(
    app: Option<&slint::android::AndroidApp>,
    method: &str,
    enabled: bool,
) {
    let Some(app) = app else { return };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        env.with_local_frame(4, |env| -> jni::errors::Result<()> {
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let jmethod = match method {
                "setRemindersEnabled" => jni::jni_str!("setRemindersEnabled"),
                _ => jni::jni_str!("setWaterRemindersEnabled"),
            };
            let _ = env.call_method(
                &activity,
                jmethod,
                jni::jni_sig!("(Z)V"),
                &[jni::objects::JValue::Bool(enabled)],
            );
            std::mem::forget(activity);
            Ok(())
        })
    });
}

#[cfg(not(target_os = "android"))]
fn set_android_reminder_flag(_: Option<&()>, _: &str, _: bool) {}

#[cfg(target_os = "android")]
fn set_android_quiet_hours(
    app: Option<&slint::android::AndroidApp>,
    enabled: bool,
    start_h: i32,
    end_h: i32,
) {
    let Some(app) = app else { return };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        env.with_local_frame(4, |env| -> jni::errors::Result<()> {
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let _ = env.call_method(
                &activity,
                jni::jni_str!("setQuietHours"),
                jni::jni_sig!("(ZII)V"),
                &[
                    jni::objects::JValue::Bool(enabled),
                    jni::objects::JValue::Int(start_h.clamp(0, 23)),
                    jni::objects::JValue::Int(end_h.clamp(0, 23)),
                ],
            );
            std::mem::forget(activity);
            Ok(())
        })
    });
}

#[cfg(not(target_os = "android"))]
fn set_android_quiet_hours(_: Option<&()>, _: bool, _: i32, _: i32) {}

#[cfg(target_os = "android")]
fn set_android_daily_summary(app: Option<&slint::android::AndroidApp>, enabled: bool, hour24: i32) {
    let Some(app) = app else { return };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        env.with_local_frame(4, |env| -> jni::errors::Result<()> {
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let _ = env.call_method(
                &activity,
                jni::jni_str!("setDailySummary"),
                jni::jni_sig!("(ZI)V"),
                &[
                    jni::objects::JValue::Bool(enabled),
                    jni::objects::JValue::Int(hour24.clamp(0, 23)),
                ],
            );
            std::mem::forget(activity);
            Ok(())
        })
    });
}

#[cfg(not(target_os = "android"))]
fn set_android_daily_summary(_: Option<&()>, _: bool, _: i32) {}

#[cfg(target_os = "android")]
fn get_android_last_backup(app: Option<&slint::android::AndroidApp>) -> String {
    let Some(app) = app else {
        return "No backup yet".to_string();
    };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return "No backup yet".to_string();
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let out = vm.attach_current_thread(|env| -> jni::errors::Result<String> {
        env.with_local_frame(8, |env| -> jni::errors::Result<String> {
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let res = env.call_method(
                &activity,
                jni::jni_str!("getLastBackupLabel"),
                jni::jni_sig!("()Ljava/lang/String;"),
                &[],
            );
            std::mem::forget(activity);
            if let Ok(val) = res {
                if let Ok(obj) = val.l() {
                    if !obj.is_null() {
                        let jstr = unsafe { jni::objects::JString::from_raw(env, obj.as_raw()) };
                        let s = jstr.to_string();
                        std::mem::forget(jstr);
                        return Ok(s);
                    }
                }
            }
            Ok("No backup yet".to_string())
        })
    });
    out.unwrap_or_else(|_| "No backup yet".to_string())
}

#[cfg(not(target_os = "android"))]
fn get_android_last_backup(_: Option<&()>) -> String {
    "No backup yet".to_string()
}

#[cfg(target_os = "android")]
fn get_android_utc_offset_secs(app: Option<&slint::android::AndroidApp>) -> i64 {
    let Some(app) = app else { return 19_800 };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return 19_800;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let out = vm.attach_current_thread(|env| -> jni::errors::Result<i64> {
        env.with_local_frame(4, |env| -> jni::errors::Result<i64> {
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let res = env.call_method(
                &activity,
                jni::jni_str!("getUtcOffsetSeconds"),
                jni::jni_sig!("()I"),
                &[],
            );
            std::mem::forget(activity);
            if let Ok(val) = res {
                if let Ok(secs) = val.i() {
                    return Ok(secs as i64);
                }
            }
            Ok(19_800)
        })
    });
    out.unwrap_or(19_800)
}

#[cfg(not(target_os = "android"))]
fn get_android_utc_offset_secs(_: Option<&()>) -> i64 {
    19_800
}

#[cfg(target_os = "android")]
fn get_android_week_start_sun(app: Option<&slint::android::AndroidApp>) -> bool {
    let Some(app) = app else { return false };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return false;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let out = vm.attach_current_thread(|env| -> jni::errors::Result<bool> {
        env.with_local_frame(4, |env| -> jni::errors::Result<bool> {
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let res = env.call_method(
                &activity,
                jni::jni_str!("isWeekStartSunday"),
                jni::jni_sig!("()Z"),
                &[],
            );
            std::mem::forget(activity);
            if let Ok(val) = res {
                if let Ok(b) = val.z() {
                    return Ok(b);
                }
            }
            Ok(false)
        })
    });
    out.unwrap_or(false)
}

#[cfg(not(target_os = "android"))]
fn get_android_week_start_sun(_: Option<&()>) -> bool {
    false
}

fn save_habits(
    path: Option<&Path>,
    habits: &[Habit],
    dark_mode: bool,
    daily_notes: &BTreeMap<i64, (i32, String)>,
    prefs: (bool, bool, bool, bool, bool, bool, bool),
    extra: &ExtraPrefs,
) {
    let Some(path) = path else { return };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let (haptics, reminders, water, streaks, show_note, onboarded, group_by_slot) = prefs;
    let mut content = format!(
        "#DARK\t{}\n#PREFS\t{}\t{}\t{}\t{}\t{}\t{}\n#ONBOARD\t{}\n#NAME\t{}\n#PREFS2\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        if dark_mode { 1 } else { 0 },
        if haptics { 1 } else { 0 },
        if reminders { 1 } else { 0 },
        if water { 1 } else { 0 },
        if streaks { 1 } else { 0 },
        if show_note { 1 } else { 0 },
        if group_by_slot { 1 } else { 0 },
        if onboarded { 1 } else { 0 },
        escape_field(extra.user_name.trim()),
        extra.default_tab.clamp(0, 1),
        if extra.week_start_sun { 1 } else { 0 },
        if extra.show_search { 1 } else { 0 },
        if extra.streak_freeze { 1 } else { 0 },
        if extra.quiet_hours_enabled { 1 } else { 0 },
        extra.quiet_start_hour.clamp(0, 23),
        extra.quiet_end_hour.clamp(0, 23),
        if extra.daily_summary_enabled { 1 } else { 0 },
        extra.daily_summary_hour.clamp(0, 23),
    );
    for h in habits {
        let hist: Vec<String> = h
            .progress
            .iter()
            .filter(|(_, &c)| c > 0)
            .map(|(d, c)| format!("{d}:{c}"))
            .collect();
        content.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            h.id,
            h.category,
            h.slot,
            h.freq,
            h.target.max(1),
            h.custom_icon,
            hist.join(","),
            escape_field(&h.custom_time),
            escape_field(&h.title)
        ));
        if h.sort_order != h.id {
            content.push_str(&format!("#ORDER\t{}\t{}\n", h.id, h.sort_order));
        }
        if !h.skipped.is_empty() {
            let sk: Vec<String> = h.skipped.iter().map(|d| d.to_string()).collect();
            content.push_str(&format!("#SKIP\t{}\t{}\n", h.id, sk.join(",")));
        }
        if h.freq == 3 || h.days_mask != 0x7f {
            content.push_str(&format!("#DAYS\t{}\t{}\n", h.id, h.days_mask));
        }
    }
    for (&day, (mood, text)) in daily_notes {
        if *mood > 0 || !text.trim().is_empty() {
            content.push_str(&format!(
                "#NOTE\t{}\t{}\t{}\n",
                day,
                mood,
                escape_field(text.trim())
            ));
        }
    }
    let tmp_path = path.with_extension("tsv.tmp");
    let wrote_ok = match fs::write(&tmp_path, &content) {
        Ok(()) => match fs::rename(&tmp_path, path) {
            Ok(()) => true,
            Err(err) => {
                let _ = fs::remove_file(&tmp_path);
                eprintln!("save_habits rename failed ({err}), falling back to direct write");
                fs::write(path, &content).is_ok()
            }
        },
        Err(err) => {
            let _ = fs::remove_file(&tmp_path);
            eprintln!("save_habits tmp write failed ({err}), falling back to direct write");
            fs::write(path, &content).is_ok()
        }
    };
    if !wrote_ok {
        eprintln!("save_habits failed to persist {}", path.display());
    }
}

fn file_mtime(path: Option<&Path>) -> Option<SystemTime> {
    fs::metadata(path?).ok()?.modified().ok()
}

fn roll_day_if_needed(st: &mut AppState) {
    let today = today_epoch_day();
    if today != st.last_today {
        if st.selected_day == st.last_today {
            st.selected_day = today;
        }
        let (y, m, _) = format_epoch_day_parts(today);
        st.cal_year = y;
        st.cal_month = m;
        st.last_today = today;
        st.stats_dirty = true;
    }
}

/// Reloads habits/notes if ReminderActionReceiver updated `habits_v2.tsv` while app was alive.
fn reload_if_modified_externally(st: &mut AppState) {
    let cur = file_mtime(st.save_path.as_deref());
    let is_newer = match (cur, st.last_disk_mtime) {
        (Some(c), Some(prev)) => c > prev,
        (Some(_), None) => true,
        _ => false,
    };
    if is_newer {
        let today = today_epoch_day();
        let (habits, _dark, daily_notes, _prefs, _extra) = load_state(st.save_path.as_deref(), today);
        st.habits = habits;
        st.daily_notes = daily_notes;
        st.next_id = st.habits.iter().map(|h| h.id).max().unwrap_or(0) + 1;
        st.stats_dirty = true;
        st.last_disk_mtime = cur;
    }
}

fn save_state_ref(st: &AppState) {
    save_habits(
        st.save_path.as_deref(),
        &st.habits,
        st.dark_mode,
        &st.daily_notes,
        (
            st.haptics_enabled,
            st.reminders_enabled,
            st.water_reminders_enabled,
            st.show_streaks,
            st.show_daily_note,
            st.onboarding_done,
            st.group_by_slot,
        ),
        &st.extra,
    );
}

fn save_and_stamp(st: &mut AppState) {
    save_state_ref(st);
    st.last_disk_mtime = file_mtime(st.save_path.as_deref());
}

fn seed_habits(_today: i64) -> Vec<Habit> {
    let mut habits = Vec::new();
    let _ = ensure_requested_habits(&mut habits);
    habits
}

fn ensure_requested_habits(habits: &mut Vec<Habit>) -> bool {
    let mut changed = false;

    // Remove the old 4 separate water checkpoint cards if present
    let before = habits.len();
    habits.retain(|h| {
        let lower = h.title.trim().to_ascii_lowercase();
        !lower.starts_with("drink water 1l (")
    });
    if habits.len() != before {
        changed = true;
    }

    // Upgrade any existing "Drink 4L Water" / "Drink Water 4L Daily" to target=4
    for h in habits.iter_mut() {
        let lower = h.title.trim().to_ascii_lowercase();
        if (lower == "drink water 4l daily" || lower == "drink 4l water") && h.target != 4 {
            h.target = 4;
            changed = true;
        }
    }

    let required: [(&str, i32, i32, &str, i32); 14] = [
        ("Wake Up 4am", 0, 0, "04:00", 1),
        ("Drink 4L Water", 0, 0, "08:00", 4),
        ("Running 30min", 0, 0, "05:30", 1),
        ("Walking 1hr", 0, 0, "06:30", 1),
        ("Exercise 30min", 0, 0, "07:30", 1),
        ("Meditation 15min", 3, 0, "08:30", 1),
        ("No Sugar", 0, 3, "", 1),
        ("No Junk Food", 0, 3, "", 1),
        ("No Alcohol", 0, 3, "", 1),
        ("No Sex", 3, 3, "", 1),
        ("30 Min Book Read", 1, 2, "20:00", 1),
        ("Write Journal", 3, 2, "21:00", 1),
        ("3hrs Screen Time", 2, 3, "", 1),
        ("Sleep 7-8 Hours", 0, 2, "22:00", 1),
    ];
    let mut next_id = habits.iter().map(|h| h.id).max().unwrap_or(0) + 1;
    for (title, category, slot, custom_time, target) in required {
        let target_lower = title.to_ascii_lowercase();
        let exists = habits
            .iter()
            .any(|h| h.title.trim().to_ascii_lowercase() == target_lower);
        if !exists {
            habits.push(Habit {
                id: next_id,
                title: title.to_string(),
                category,
                slot,
                custom_time: custom_time.to_string(),
                freq: 0,
                target,
                custom_icon: -1,
                sort_order: next_id,
                days_mask: 0x7f,
                progress: BTreeMap::new(),
                skipped: BTreeSet::new(),
            });
            next_id += 1;
            changed = true;
        }
    }
    changed
}

fn load_state(
    path: Option<&Path>,
    today: i64,
) -> (Vec<Habit>, bool, BTreeMap<i64, (i32, String)>, (bool, bool, bool, bool, bool, bool, bool), ExtraPrefs) {
    if let Some(path) = path {
        if let Ok(text) = fs::read_to_string(path) {
            let mut habits: Vec<Habit> = Vec::new();
            let mut dark_mode = true;
            let mut prefs = (true, true, true, true, true, false, false);
            let mut extra = ExtraPrefs::default();
            let mut daily_notes: BTreeMap<i64, (i32, String)> = BTreeMap::new();
            let mut pending_orders: Vec<(i32, i32)> = Vec::new();
            let mut pending_skips: Vec<(i32, Vec<i64>)> = Vec::new();
            let mut pending_days: Vec<(i32, u8)> = Vec::new();
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("#DARK\t") {
                    dark_mode = rest.trim() != "0";
                    continue;
                }
                if let Some(rest) = line.strip_prefix("#ONBOARD\t") {
                    prefs.5 = rest.trim() != "0";
                    continue;
                }
                if let Some(rest) = line.strip_prefix("#NAME\t") {
                    extra.user_name = unescape_field(rest.trim());
                    continue;
                }
                if let Some(rest) = line.strip_prefix("#PREFS2\t") {
                    let p: Vec<&str> = rest.split('\t').collect();
                    if p.len() >= 9 {
                        extra.default_tab = p[0].trim().parse::<i32>().unwrap_or(0).clamp(0, 1);
                        extra.week_start_sun = p[1].trim() != "0";
                        extra.show_search = p[2].trim() != "0";
                        extra.streak_freeze = p[3].trim() != "0";
                        extra.quiet_hours_enabled = p[4].trim() != "0";
                        extra.quiet_start_hour = p[5].trim().parse::<i32>().unwrap_or(22).clamp(0, 23);
                        extra.quiet_end_hour = p[6].trim().parse::<i32>().unwrap_or(6).clamp(0, 23);
                        extra.daily_summary_enabled = p[7].trim() != "0";
                        extra.daily_summary_hour = p[8].trim().parse::<i32>().unwrap_or(21).clamp(0, 23);
                    }
                    continue;
                }
                if let Some(rest) = line.strip_prefix("#PREFS\t") {
                    let p: Vec<&str> = rest.split('\t').collect();
                    if p.len() >= 5 {
                        prefs.0 = p[0].trim() != "0";
                        prefs.1 = p[1].trim() != "0";
                        prefs.2 = p[2].trim() != "0";
                        prefs.3 = p[3].trim() != "0";
                        prefs.4 = p[4].trim() != "0";
                    }
                    if p.len() >= 6 {
                        prefs.6 = p[5].trim() != "0";
                    }
                    continue;
                }
                if let Some(rest) = line.strip_prefix("#ORDER\t") {
                    let mut p = rest.split('\t');
                    if let (Some(id_s), Some(ord_s)) = (p.next(), p.next()) {
                        if let (Ok(id), Ok(ord)) = (id_s.parse::<i32>(), ord_s.parse::<i32>()) {
                            pending_orders.push((id, ord));
                        }
                    }
                    continue;
                }
                if let Some(rest) = line.strip_prefix("#SKIP\t") {
                    let mut p = rest.split('\t');
                    if let (Some(id_s), Some(days_s)) = (p.next(), p.next()) {
                        if let Ok(id) = id_s.parse::<i32>() {
                            let days: Vec<i64> = days_s
                                .split(',')
                                .filter_map(|s| s.parse::<i64>().ok())
                                .collect();
                            pending_skips.push((id, days));
                        }
                    }
                    continue;
                }
                if let Some(rest) = line.strip_prefix("#DAYS\t") {
                    let mut p = rest.split('\t');
                    if let (Some(id_s), Some(mask_s)) = (p.next(), p.next()) {
                        if let (Ok(id), Ok(mask)) = (id_s.parse::<i32>(), mask_s.trim().parse::<u8>()) {
                            let clean = mask & 0x7f;
                            if clean != 0 {
                                pending_days.push((id, clean));
                            }
                        }
                    }
                    continue;
                }
                if let Some(rest) = line.strip_prefix("#NOTE\t") {
                    let parts: Vec<&str> = rest.splitn(3, '\t').collect();
                    if parts.len() >= 2 {
                        if let (Ok(day), Ok(mood)) =
                            (parts[0].parse::<i64>(), parts[1].parse::<i32>())
                        {
                            let note = if parts.len() >= 3 {
                                unescape_field(parts[2])
                            } else {
                                String::new()
                            };
                            if mood > 0 || !note.trim().is_empty() {
                                daily_notes.insert(day, (mood.clamp(0, 4), note));
                            }
                        }
                    }
                    continue;
                }
                let fields: Vec<&str> = line.split('\t').collect();
                let (id_s, cat_s, slot_s, freq_s, target, custom_icon, hist_s, custom_time, title) =
                    if fields.len() >= 9 {
                        (
                            fields[0],
                            fields[1],
                            fields[2],
                            fields[3],
                            fields[4].parse::<i32>().unwrap_or(1).max(1),
                            fields[5].parse::<i32>().unwrap_or(-1).clamp(-1, 8),
                            fields[6],
                            unescape_field(fields[7]),
                            unescape_field(&fields[8..].join("\t")),
                        )
                    } else if fields.len() >= 8 {
                        (
                            fields[0],
                            fields[1],
                            fields[2],
                            fields[3],
                            fields[4].parse::<i32>().unwrap_or(1).max(1),
                            -1,
                            fields[5],
                            unescape_field(fields[6]),
                            unescape_field(&fields[7..].join("\t")),
                        )
                    } else if fields.len() >= 7 {
                        (
                            fields[0],
                            fields[1],
                            fields[2],
                            fields[3],
                            1,
                            -1,
                            fields[4],
                            unescape_field(fields[5]),
                            unescape_field(&fields[6..].join("\t")),
                        )
                    } else if fields.len() == 6 {
                        (
                            fields[0],
                            fields[1],
                            fields[2],
                            fields[3],
                            1,
                            -1,
                            fields[4],
                            String::new(),
                            unescape_field(fields[5]),
                        )
                    } else {
                        continue;
                    };
                let (Ok(id), Ok(category), Ok(slot), Ok(freq)) = (
                    id_s.parse::<i32>(),
                    cat_s.parse::<i32>(),
                    slot_s.parse::<i32>(),
                    freq_s.parse::<i32>(),
                ) else {
                    continue;
                };
                let mut progress = BTreeMap::new();
                if !hist_s.is_empty() {
                    for entry in hist_s.split(',') {
                        if let Some((day_s, cnt_s)) = entry.split_once(':') {
                            if let (Ok(day), Ok(cnt)) = (day_s.parse::<i64>(), cnt_s.parse::<i32>())
                            {
                                if cnt > 0 {
                                    progress.insert(day, cnt);
                                }
                            }
                        } else if let Ok(day) = entry.parse::<i64>() {
                            progress.insert(day, target);
                        }
                    }
                }
                habits.push(Habit {
                    id,
                    title,
                    category: category.clamp(0, (CATEGORIES.len() - 1) as i32),
                    slot: slot.clamp(0, (SLOTS.len() - 1) as i32),
                    custom_time: sanitize_custom_time(&custom_time),
                    freq: freq.clamp(0, (FREQS.len() - 1) as i32),
                    days_mask: 0x7f,
                    target,
                    custom_icon,
                    sort_order: id,
                    progress,
                    skipped: BTreeSet::new(),
                });
            }
            for (id, ord) in pending_orders {
                if let Some(h) = habits.iter_mut().find(|h| h.id == id) {
                    h.sort_order = ord;
                }
            }
            for (id, days) in pending_skips {
                if let Some(h) = habits.iter_mut().find(|h| h.id == id) {
                    for d in days {
                        h.skipped.insert(d);
                    }
                }
            }
            for (id, mask) in pending_days {
                if let Some(h) = habits.iter_mut().find(|h| h.id == id) {
                    h.days_mask = mask;
                }
            }
            return (habits, dark_mode, daily_notes, prefs, extra);
        }
    }
    let mut habits = seed_habits(today);
    if habits.is_empty() {
        ensure_requested_habits(&mut habits);
    }
    (habits, true, BTreeMap::new(), (true, true, true, true, true, false, false), ExtraPrefs::default())
}

fn effective_time_label(h: &Habit) -> String {
    let trimmed = h.custom_time.trim();
    if !trimmed.is_empty() {
        trimmed.to_string()
    } else {
        slot_time_label(h.slot).to_string()
    }
}

/// Parses HH:MM into minutes from midnight for chronological sorting (ANY -> 9999).
fn time_sort_key(label: &str) -> i32 {
    if let Some((hh, mm)) = label.split_once(':') {
        if let (Ok(h), Ok(m)) = (hh.trim().parse::<i32>(), mm.trim().parse::<i32>()) {
            return h.clamp(0, 23) * 60 + m.clamp(0, 59);
        }
    }
    9999
}

fn infer_slot_from_time(hhmm: &str) -> i32 {
    if let Some((hh, _)) = hhmm.split_once(':') {
        if let Ok(h) = hh.trim().parse::<i32>() {
            return match h.clamp(0, 23) {
                4..=11 => 0,  // MORNING
                12..=16 => 1, // AFTERNOON
                _ => 2,       // EVENING / NIGHT
            };
        }
    }
    3 // ANYTIME
}

fn slot_time_label(slot: i32) -> &'static str {
    match slot {
        0 => "07:00",
        1 => "13:00",
        2 => "20:00",
        _ => "ANY",
    }
}

/// Automatically picks the best custom PNG icon index from habit title keywords,
/// falling back to the habit's category.
/// 0=sunrise, 1=book, 2=run, 3=water, 4=workout, 5=mind, 6=work, 7=sleep
fn pick_icon_id(title: &str, category: i32) -> i32 {
    let t = title.to_ascii_lowercase();
    if t.contains("sugar") || t.contains("sweet") || t.contains("chocolate") || t.contains("junk") || t.contains("alcohol") {
        8 // White (No Sugar / No Junk Food / No Alcohol)
    } else if t.contains("wake") || t.contains("early") || t.contains("morning") || t.contains("sun") || t.contains("alarm") || t.contains("uthna") {
        0
    } else if t.contains("read") || t.contains("book") || t.contains("study") || t.contains("learn") || t.contains("page") || t.contains("padh") || t.contains("note") {
        1
    } else if t.contains("run") || t.contains("walk") || t.contains("jog") || t.contains("step") || t.contains("cardio") || t.contains("sprint") {
        2
    } else if t.contains("water") || t.contains("drink") || t.contains("hydrat") || t.contains("paani") {
        3
    } else if t.contains("gym") || t.contains("workout") || t.contains("pushup") || t.contains("pullup") || t.contains("squat") || t.contains("exercise") || t.contains("fitness") || t.contains("lift") {
        4
    } else if t.contains("meditat") || t.contains("yoga") || t.contains("breath") || t.contains("mind") || t.contains("journal") || t.contains("pray") || t.contains("calm") || t.contains("no sex") || t.contains("nofap") {
        5
    } else if t.contains("code") || t.contains("work") || t.contains("laptop") || t.contains("project") || t.contains("dev") || t.contains("trade") || t.contains("office") || t.contains("build") {
        6
    } else if t.contains("sleep") || t.contains("night") || t.contains("bed") || t.contains("rest") || t.contains("nap") || t.contains("so") {
        7
    } else {
        match category {
            0 => 4, // HEALTH -> workout
            1 => 1, // STUDY -> book
            2 => 6, // WORK -> work
            3 => 5, // MIND -> mind
            _ => 0, // GENERAL -> sunrise
        }
    }
}

fn pick_color_id(title: &str) -> i32 {
    let t = title.to_ascii_lowercase();
    if t.contains("wake") {
        0 // Amber
    } else if t.contains("water") {
        1 // Cyan
    } else if t.contains("running") {
        2 // Coral
    } else if t.contains("walking") {
        3 // Mint
    } else if t.contains("exercise") {
        4 // Orange
    } else if t.contains("meditation") {
        5 // Lavender
    } else if t.contains("sugar") {
        6 // Rose
    } else if t.contains("junk") {
        7 // Lime
    } else if t.contains("alcohol") {
        8 // Slate
    } else if t.contains("no sex") || t.contains("nofap") {
        9 // Fuchsia
    } else if t.contains("book") || t.contains("read") {
        10 // Sky
    } else if t.contains("journal") {
        11 // Violet
    } else if t.contains("screen") {
        12 // Emerald
    } else if t.contains("sleep") {
        13 // Indigo
    } else {
        -1
    }
}

#[cfg(target_os = "android")]
fn trigger_haptic(app: Option<&slint::android::AndroidApp>) {
    let Some(app) = app else { return };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        env.with_local_frame(4, |env| -> jni::errors::Result<()> {
            // `activity_as_ptr()` is a borrowed global ref owned by android-activity; forget prevents DeleteLocalRef.
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let _ = env.call_method(&activity, jni::jni_str!("vibrateTick"), jni::jni_sig!("()V"), &[]);
            std::mem::forget(activity);
            Ok(())
        })
    });
}

#[cfg(not(target_os = "android"))]
fn trigger_haptic(_: Option<&()>) {}

#[cfg(target_os = "android")]
fn sync_habit_alarm(app: Option<&slint::android::AndroidApp>, id: i32, title: &str, hhmm: &str) {
    let Some(app) = app else { return };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return;
    }
    let parsed_time = hhmm.split_once(':').and_then(|(hh, mm)| {
        let h = hh.trim().parse::<i32>().ok()?;
        let m = mm.trim().parse::<i32>().ok()?;
        Some((h.clamp(0, 23), m.clamp(0, 59)))
    });
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        // Explicit local frame ensures any transient JNI refs are released immediately.
        env.with_local_frame(8, |env| -> jni::errors::Result<()> {
            // `activity_as_ptr()` is a borrowed global ref owned by android-activity; forget prevents DeleteLocalRef.
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            if let Some((h, m)) = parsed_time {
                let jtitle = env.new_string(title)?;
                let _ = env.call_method(
                    &activity,
                    jni::jni_str!("scheduleHabit"),
                    jni::jni_sig!("(ILjava/lang/String;II)V"),
                    &[
                        jni::objects::JValue::Int(id),
                        jni::objects::JValue::Object(&jtitle),
                        jni::objects::JValue::Int(h),
                        jni::objects::JValue::Int(m),
                    ],
                );
            } else {
                let _ = env.call_method(
                    &activity,
                    jni::jni_str!("cancelHabit"),
                    jni::jni_sig!("(I)V"),
                    &[jni::objects::JValue::Int(id)],
                );
            }
            std::mem::forget(activity);
            Ok(())
        })
    });
}

#[cfg(target_os = "android")]
fn cancel_habit_alarm(app: Option<&slint::android::AndroidApp>, id: i32) {
    sync_habit_alarm(app, id, "", "");
}

fn sync_ui(window: &MainWindow, state: &mut AppState) {
    roll_day_if_needed(state);
    let today = today_epoch_day();
    let sel_day = state.selected_day;
    let (sel_y, sel_m, _sel_d) = format_epoch_day_parts(sel_day);
    let sel_month_name = MONTHS
        .get((sel_m.saturating_sub(1)) as usize)
        .copied()
        .unwrap_or("Month");
    window.set_today_date(SharedString::from(if sel_day == today {
        let name = state.extra.user_name.trim();
        if name.is_empty() {
            "Today".to_string()
        } else {
            format!("Hi, {name}")
        }
    } else {
        format!("{sel_month_name} {sel_y}")
    }));
    window.set_user_name(SharedString::from(state.extra.user_name.as_str()));
    window.set_default_tab(state.extra.default_tab);
    window.set_week_start_sun(state.extra.week_start_sun);
    window.set_show_search(state.extra.show_search);
    window.set_streak_freeze(state.extra.streak_freeze);
    window.set_quiet_hours_enabled(state.extra.quiet_hours_enabled);
    window.set_quiet_hours_label(SharedString::from(format!(
        "{:02}:00 – {:02}:00",
        state.extra.quiet_start_hour, state.extra.quiet_end_hour
    )));
    window.set_quiet_start_label(SharedString::from(format!(
        "{:02}:00",
        state.extra.quiet_start_hour
    )));
    window.set_quiet_end_label(SharedString::from(format!(
        "{:02}:00",
        state.extra.quiet_end_hour
    )));
    window.set_daily_summary_enabled(state.extra.daily_summary_enabled);
    window.set_daily_summary_label(SharedString::from(format!(
        "{}",
        format_12h_inline(&format!("{:02}:00", state.extra.daily_summary_hour))
    )));
    window.set_last_backup_label(SharedString::from(state.last_backup_label.as_str()));
    window.set_selected_date_sub(SharedString::from(format_short_date(sel_day)));
    window.set_dark_mode(state.dark_mode);
    window.global::<Theme>().set_dark_mode(state.dark_mode);
    window.set_active_filter(state.active_filter);
    window.set_category_filter(state.category_filter);
    window.set_heatmap_expanded(state.heatmap_expanded);
    window.set_graph_days(state.graph_days);
    window.set_now_time_label(SharedString::from(current_time_ist()));
    window.set_is_viewing_today(sel_day == today);

    // 12-week horizontally scrollable date strip (84 days: past 11 weeks + current week)
    let week_idx = if state.extra.week_start_sun {
        (weekday_mon_index(today) + 1) % 7
    } else {
        weekday_mon_index(today)
    };
    let current_week_start = today - week_idx as i64;
    let total_weeks = 12i64;
    let strip_start = current_week_start - (total_weeks - 1) * 7;
    let total_days = total_weeks * 7;
    let total_habits = state.habits.len();
    let week_days: Vec<WeekDayItem> = (0..total_days)
        .map(|i| {
            let day = strip_start + i;
            let (_, _, dom) = format_epoch_day_parts(day);
            let done_cnt = state
                .habits
                .iter()
                .filter(|h| h.is_completed_today(day))
                .count();
            WeekDayItem {
                day_offset: (day - today) as i32,
                letter: SharedString::from(day_initial(day)),
                day_num: SharedString::from(format!("{dom}")),
                is_today: day == today,
                is_selected: day == sel_day,
                has_done: done_cnt > 0,
                all_done: total_habits > 0 && done_cnt == total_habits,
            }
        })
        .collect();
    window.set_week_days(ModelRc::new(VecModel::from(week_days)));
    let sel_week_idx = ((sel_day - strip_start).div_euclid(7)).clamp(0, total_weeks - 1) as i32;
    window.set_week_scroll_index(sel_week_idx);

    // Day initials for the 7-day strip headers (respects week_start_sun)
    window.set_d0_lbl(SharedString::from(day_initial(current_week_start)));
    window.set_d1_lbl(SharedString::from(day_initial(current_week_start + 1)));
    window.set_d2_lbl(SharedString::from(day_initial(current_week_start + 2)));
    window.set_d3_lbl(SharedString::from(day_initial(current_week_start + 3)));
    window.set_d4_lbl(SharedString::from(day_initial(current_week_start + 4)));
    window.set_d5_lbl(SharedString::from(day_initial(current_week_start + 5)));
    window.set_d6_lbl(SharedString::from(day_initial(current_week_start + 6)));

    let total = state.habits.len() as i32;
    let completed = state
        .habits
        .iter()
        .filter(|h| h.is_completed_today(sel_day))
        .count() as i32;
    let today_completed = state
        .habits
        .iter()
        .filter(|h| h.is_completed_today(today))
        .count() as i32;
    let total_checkins: i32 = state
        .habits
        .iter()
        .map(|h| h.total_checkins() as i32)
        .sum();
    window.set_total_checkins(total_checkins);

    // Recompute expensive Stats models (42-cell heatmap, bars, breakdown, insights) lazily:
    // only when the Stats tab is visible and data/range/month changed.
    let should_recompute_stats = window.get_show_stats() && state.stats_dirty;
    if should_recompute_stats {
        state.stats_dirty = false;
    }

    // Earliest recorded day across all habits (fallback: today if no history yet)
    let first_active_day = if should_recompute_stats {
        state
            .habits
            .iter()
            .flat_map(|h| h.progress.keys().copied())
            .min()
            .unwrap_or(today)
            .min(today)
    } else {
        today
    };

    if should_recompute_stats {
        let best_streak = state
            .habits
            .iter()
            .map(|h| h.current_streak_with_freeze(today, state.extra.streak_freeze))
            .max()
            .unwrap_or(0);
        let _total_checkins_unused = total_checkins;

        // Overall current streak: consecutive days ending today/yesterday with >= 80% due habits completed
        let overall_day_ok = |day: i64| -> bool {
            let due_total = state.habits.iter().filter(|h| h.is_due_on(day)).count() as i32;
            if due_total == 0 {
                return false;
            }
            let done_cnt = state
                .habits
                .iter()
                .filter(|h| h.is_due_on(day) && h.is_completed_today(day))
                .count() as i32;
            calc_percent(done_cnt, due_total) >= 80
        };
        let mut current_streak = 0i32;
        let mut streak_cursor = if overall_day_ok(today) {
            today
        } else if overall_day_ok(today - 1) {
            today - 1
        } else {
            -1
        };
        if streak_cursor >= 0 {
            for _ in 0..365 {
                if overall_day_ok(streak_cursor) {
                    current_streak += 1;
                    streak_cursor -= 1;
                } else {
                    break;
                }
            }
        }

        // Real monthly calendar (42 cells: 6 weeks x 7 days, Mon..Sun)
        let month_name = MONTHS
            .get((state.cal_month.saturating_sub(1)) as usize)
            .copied()
            .unwrap_or("Month");
        window.set_calendar_month_label(SharedString::from(format!("{month_name} {}", state.cal_year)));

        let first_day = days_from_civil(state.cal_year, state.cal_month, 1);
        let leading_blanks = if state.extra.week_start_sun {
            (weekday_mon_index(first_day) + 1) % 7
        } else {
            weekday_mon_index(first_day)
        };
        let dim = days_in_month(state.cal_year, state.cal_month) as usize;

        let mut heat_cells = Vec::with_capacity(42);
        let mut month_done = 0i32;
        let mut month_due = 0i32;

        for idx in 0..42usize {
            if idx < leading_blanks || idx >= leading_blanks + dim {
                heat_cells.push(HeatmapCell {
                    level: 0,
                    day_num: SharedString::from(""),
                    date_str: SharedString::from(""),
                    done_count: 0,
                    is_today: false,
                    in_month: false,
                    is_future: false,
                });
                continue;
            }
            let d = (idx - leading_blanks + 1) as u64;
            let day = days_from_civil(state.cal_year, state.cal_month, d);
            let is_future = day > today;
            let is_today = day == today;
            let due_habits: Vec<&Habit> = state.habits.iter().filter(|h| h.is_due_on(day)).collect();
            let due_total = due_habits.len() as i32;
            let done_day = if is_future {
                0
            } else {
                due_habits
                    .iter()
                    .filter(|h| h.is_completed_today(day))
                    .count() as i32
            };

            let level = if is_future || due_total == 0 {
                0
            } else if day < first_active_day {
                if done_day == 0 {
                    0
                } else {
                    status_level(calc_percent(done_day, due_total), true)
                }
            } else {
                month_done += done_day;
                month_due += due_total;
                if done_day == 0 {
                    4 // Missed (0% on an active due day)
                } else {
                    status_level(calc_percent(done_day, due_total), true)
                }
            };

            heat_cells.push(HeatmapCell {
                level,
                day_num: SharedString::from(format!("{d}")),
                date_str: SharedString::from(format_epoch_day(day)),
                done_count: done_day,
                is_today,
                in_month: true,
                is_future,
            });
        }

        let month_rate = calc_percent(month_done, month_due);
        let today_percent = calc_percent(today_completed, total);

        window.set_heatmap_range(SharedString::from(format!(
            "{month_name} {}",
            state.cal_year
        )));
        window.set_selected_day_label(SharedString::from(format!(
            "{}  ·  {} / {} completed",
            format_epoch_day(sel_day),
            completed,
            total
        )));

        window.set_total_count(total);
        window.set_completed_count(today_completed);
        window.set_today_percent(today_percent);
        window.set_selected_done_count(completed);
        window.set_current_streak(current_streak);
        window.set_best_streak(best_streak);
        // Total check-ins already computed once above and applied to `window.set_total_checkins`.
        window.set_month_rate(month_rate);
        window.set_ring_path(SharedString::from(build_ring_path(today_completed, total)));
        window.set_heatmap(ModelRc::new(VecModel::from(heat_cells)));

        // Selected Stats range (7, 14, 30, or 0 = All since first_active_day)
        let all_span = (today - first_active_day + 1).clamp(1, 365);
        let range_span = match state.graph_days {
            14 => 14i64,
            30 => 30i64,
            0 => all_span,
            _ => 7i64,
        };
        let bar_days = range_span.min(30);
        let weekly_bars: Vec<DailyBarItem> = (0..bar_days)
            .rev()
            .map(|offset| {
                let day = today - offset;
                let due_total = state.habits.iter().filter(|h| h.is_due_on(day)).count() as i32;
                let done_cnt = state
                    .habits
                    .iter()
                    .filter(|h| h.is_due_on(day) && h.is_completed_today(day))
                    .count() as i32;
                let pct = calc_percent(done_cnt, due_total);
                let level = status_level(pct, due_total > 0);
                let (_, _, dom) = format_epoch_day_parts(day);
                DailyBarItem {
                    label: SharedString::from(if bar_days > 14 {
                        if offset == 0 || offset % 5 == 0 {
                            format!("{dom}")
                        } else {
                            String::new()
                        }
                    } else if bar_days == 14 {
                        format!("{dom}")
                    } else {
                        day_initial(day).to_string()
                    }),
                    date_str: SharedString::from(format_epoch_day(day)),
                    done_count: done_cnt,
                    due_count: due_total,
                    percent: pct,
                    level,
                    is_today: offset == 0,
                }
            })
            .collect();
        window.set_weekly_bars(ModelRc::new(VecModel::from(weekly_bars)));
        window.set_selected_bar_label(SharedString::from(format!(
            "{}  ·  {} / {} completed ({}%)",
            format_short_date(today),
            today_completed,
            total,
            today_percent
        )));

        // Mood History Graph over the same selected range (bar_days)
        let mut mood_sum = 0i32;
        let mut mood_cnt = 0i32;
        let mood_bars: Vec<MoodBarItem> = (0..bar_days)
            .rev()
            .map(|offset| {
                let day = today - offset;
                let (mood, note) = state
                    .daily_notes
                    .get(&day)
                    .cloned()
                    .unwrap_or((0, String::new()));
                if mood > 0 {
                    mood_sum += mood;
                    mood_cnt += 1;
                }
                let (_, _, dom) = format_epoch_day_parts(day);
                MoodBarItem {
                    label: SharedString::from(if bar_days > 14 {
                        if offset == 0 || offset % 5 == 0 {
                            format!("{dom}")
                        } else {
                            String::new()
                        }
                    } else if bar_days == 14 {
                        format!("{dom}")
                    } else {
                        day_initial(day).to_string()
                    }),
                    date_str: SharedString::from(format_short_date(day)),
                    mood,
                    percent: mood * 25,
                    mood_label: SharedString::from(mood_name(mood)),
                    note: SharedString::from(note),
                    is_today: offset == 0,
                }
            })
            .collect();
        let avg_mood_label = if mood_cnt == 0 {
            "No mood logs yet".to_string()
        } else {
            let avg = mood_sum as f32 / mood_cnt as f32;
            let rounded = avg.round() as i32;
            format!("Avg: {} ({avg:.1}/4)", mood_name(rounded))
        };
        window.set_mood_bars(ModelRc::new(VecModel::from(mood_bars)));
        window.set_avg_mood_label(SharedString::from(avg_mood_label));

        let effective_start = (today - range_span + 1).max(first_active_day);
        let roll7_start = (today - 6).max(first_active_day);
        let mut habit_stats: Vec<HabitStatItem> = state
            .habits
            .iter()
            .map(|h| {
                let mut due_cnt = 0i32;
                let mut done_cnt = 0i32;
                for d in effective_start..=today {
                    if h.is_due_on(d) {
                        due_cnt += 1;
                        if h.is_completed_today(d) {
                            done_cnt += 1;
                        }
                    }
                }
                let mut r7_due = 0i32;
                let mut r7_done = 0i32;
                for d in roll7_start..=today {
                    if h.is_due_on(d) {
                        r7_due += 1;
                        if h.is_completed_today(d) {
                            r7_done += 1;
                        }
                    }
                }
                let rate = calc_percent(done_cnt, due_cnt);
                let rolling_7 = calc_percent(r7_done, r7_due);
                HabitStatItem {
                    id: h.id,
                    title: SharedString::from(h.title.as_str()),
                    category: h.category,
                    icon_id: if h.custom_icon >= 0 {
                        h.custom_icon
                    } else {
                        pick_icon_id(&h.title, h.category)
                    },
                    rate,
                    rolling_7,
                    done_days: done_cnt,
                    due_days: due_cnt,
                    streak: h.current_streak_with_freeze(today, state.extra.streak_freeze),
                }
            })
            .collect();
        habit_stats.sort_by(|a, b| b.rate.cmp(&a.rate).then_with(|| b.streak.cmp(&a.streak)));

        // Year in Review summary (current calendar year)
        let (cur_year, _, _) = format_epoch_day_parts(today);
        let year_start = days_from_civil(cur_year, 1, 1);
        let year_checkins: i32 = state
            .habits
            .iter()
            .map(|h| {
                h.progress
                    .iter()
                    .filter(|(&d, &c)| d >= year_start && d <= today && c >= h.safe_target_i32())
                    .count() as i32
            })
            .sum();
        let year_longest_streak: i32 = state
            .habits
            .iter()
            .map(|h| h.longest_streak_in_range(year_start, today))
            .max()
            .unwrap_or(0);
        // Most improved: compare last 14 days vs previous 14 days
        let mut best_delta = 0i32;
        let mut most_improved = "Keep going".to_string();
        let rec_start = (today - 13).max(first_active_day);
        let prev_end = rec_start - 1;
        let prev_start = (prev_end - 13).max(first_active_day);
        if prev_end >= prev_start {
            for h in state.habits.iter() {
                let rate_in = |s: i64, e: i64| -> i32 {
                    let mut due = 0;
                    let mut done = 0;
                    for d in s..=e {
                        if h.is_due_on(d) {
                            due += 1;
                            if h.is_completed_today(d) {
                                done += 1;
                            }
                        }
                    }
                    calc_percent(done, due)
                };
                let delta = rate_in(rec_start, today) - rate_in(prev_start, prev_end);
                if delta > best_delta {
                    best_delta = delta;
                    most_improved = format!("{} · +{}%", h.title, delta);
                }
            }
        }
        window.set_year_label(SharedString::from(format!("{cur_year} in review")));
        window.set_year_checkins(year_checkins);
        window.set_year_longest_streak(year_longest_streak);
        window.set_year_most_improved(SharedString::from(most_improved));

        let mut best_day_label = "No data".to_string();
        let mut best_day_pct = -1i32;
        for day in effective_start..=today {
            let due_total = state.habits.iter().filter(|h| h.is_due_on(day)).count() as i32;
            if due_total == 0 {
                continue;
            }
            let done_cnt = state
                .habits
                .iter()
                .filter(|h| h.is_due_on(day) && h.is_completed_today(day))
                .count() as i32;
            let pct = calc_percent(done_cnt, due_total);
            if pct > best_day_pct {
                best_day_pct = pct;
                best_day_label = format!("{} · {}%", format_short_date(day), pct);
            }
        }
        let most_consistent = habit_stats
            .first()
            .map(|s| format!("{} · {}%", s.title, s.rate))
            .unwrap_or_else(|| "No data".to_string());
        let weakest = habit_stats
            .last()
            .map(|s| format!("{} · {}%", s.title, s.rate))
            .unwrap_or_else(|| "No data".to_string());

        window.set_habit_stats(ModelRc::new(VecModel::from(habit_stats)));
        window.set_insight_best_day(SharedString::from(best_day_label));
        window.set_insight_consistent(SharedString::from(most_consistent));
        window.set_insight_weakest(SharedString::from(weakest));

        if state.selected_cal_day > 0 {
            let cd = state.selected_cal_day;
            let date_str = format_epoch_day(cd);
            let due_total = state.habits.iter().filter(|h| h.is_due_on(cd)).count() as i32;
            let done_total = state
                .habits
                .iter()
                .filter(|h| h.is_due_on(cd) && h.is_completed_today(cd))
                .count() as i32;
            window.set_selected_cal_date(SharedString::from(date_str.clone()));
            window.set_selected_day_label(SharedString::from(format!(
                "{date_str}  ·  {done_total} / {due_total} completed"
            )));
            let mut day_items: Vec<DayHabitDetail> = state
                .habits
                .iter()
                .map(|h| {
                    let cnt = h.count_on(cd);
                    let tgt = h.safe_target_i32();
                    DayHabitDetail {
                        title: SharedString::from(h.title.as_str()),
                        category: h.category,
                        icon_id: if h.custom_icon >= 0 {
                            h.custom_icon
                        } else {
                            pick_icon_id(&h.title, h.category)
                        },
                        completed: cnt >= tgt,
                        status: SharedString::from(if tgt > 1 {
                            format!("{cnt}/{tgt}")
                        } else if cnt >= tgt {
                            "Done".to_string()
                        } else {
                            "Missed".to_string()
                        }),
                    }
                })
                .collect();
            day_items.sort_by(|a, b| b.completed.cmp(&a.completed));
            window.set_cal_day_habits(ModelRc::new(VecModel::from(day_items)));
        } else {
            window.set_selected_cal_date(SharedString::from(""));
            window.set_cal_day_habits(ModelRc::new(VecModel::from(Vec::<DayHabitDetail>::new())));
        }
    } else {
        window.set_total_count(total);
        window.set_completed_count(today_completed);
        window.set_selected_done_count(completed);
    }

    // Build HabitItem vec with deduplicated timeline labels + live red time marker
    let is_today_view = sel_day == today;
    let now_mins = current_minutes_ist();
    let build_items = |list: Vec<&Habit>| -> Vec<HabitItem> {
        let count = list.len();
        let mut prev_time = String::new();
        let mut prev_slot: i32 = -1;
        let mut now_placed = false;
        let group_on = state.group_by_slot;
        list.into_iter()
            .enumerate()
            .map(|(idx, h)| {
                let eff_time = effective_time_label(h);
                let sort_m = time_sort_key(&eff_time);
                let show_now_marker = if !group_on && is_today_view && !now_placed && sort_m >= now_mins {
                    now_placed = true;
                    true
                } else {
                    false
                };
                let show_now_after = !group_on && is_today_view && !now_placed && idx + 1 == count;
                if show_now_after {
                    now_placed = true;
                }
                let group_header = if group_on && h.slot != prev_slot {
                    prev_slot = h.slot;
                    prev_time.clear();
                    SLOTS
                        .get(h.slot as usize)
                        .copied()
                        .unwrap_or("ANYTIME")
                        .to_string()
                } else {
                    String::new()
                };
                let display_time = if eff_time == prev_time {
                    String::new()
                } else {
                    prev_time = eff_time.clone();
                    format_12h_label(&eff_time)
                };
                HabitItem {
                    color_id: if h.custom_icon >= 0 {
                        -1
                    } else {
                        pick_color_id(&h.title)
                    },
                    id: h.id,
                    title: SharedString::from(h.title.as_str()),
                    group_header: SharedString::from(group_header),
                    completed: h.is_completed_today(sel_day),
                    skipped: h.is_skipped_on(sel_day),
                    tap_count: h.count_on(sel_day),
                    target_count: h.target.max(1),
                    step_ring_path: SharedString::from(build_step_ring_path(
                        h.count_on(sel_day),
                        h.target.max(1),
                    )),
                    show_now_marker,
                    show_now_after,
                    streak: h.current_streak_with_freeze(today, state.extra.streak_freeze),
                    category: h.category,
                    category_label: SharedString::from(
                        CATEGORIES
                            .get(h.category as usize)
                            .copied()
                            .unwrap_or("GENERAL"),
                    ),
                    slot: h.slot,
                    slot_label: SharedString::from(
                        SLOTS.get(h.slot as usize).copied().unwrap_or("ANYTIME"),
                    ),
                    time_label: SharedString::from(display_time),
                    custom_time: SharedString::from(h.custom_time.as_str()),
                    icon_id: if h.custom_icon >= 0 {
                        h.custom_icon
                    } else {
                        pick_icon_id(&h.title, h.category)
                    },
                    is_last: idx + 1 == count,
                    freq: h.freq,
                    freq_label: SharedString::from(
                        FREQS.get(h.freq as usize).copied().unwrap_or("DAILY"),
                    ),
                    d0: h.is_completed_today(today - 6),
                    d1: h.is_completed_today(today - 5),
                    d2: h.is_completed_today(today - 4),
                    d3: h.is_completed_today(today - 3),
                    d4: h.is_completed_today(today - 2),
                    d5: h.is_completed_today(today - 1),
                    d6: h.is_completed_today(today),
                }
            })
            .collect()
    };

    // Sort chronologically (or grouped by slot when enabled) + live search filter
    let q = state.search_query.trim().to_ascii_lowercase();
    let mut filtered: Vec<&Habit> = state
        .habits
        .iter()
        .filter(|h| {
            let done = h.is_completed_today(sel_day);
            let status_ok = match state.active_filter {
                1 => !done,
                2 => done,
                _ => true,
            };
            let cat_ok = state.category_filter == -1 || h.category == state.category_filter;
            let search_ok = q.is_empty()
                || h.title.to_ascii_lowercase().contains(&q)
                || CATEGORIES
                    .get(h.category as usize)
                    .copied()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .contains(&q);
            status_ok && cat_ok && search_ok
        })
        .collect();
    if state.group_by_slot {
        filtered.sort_by_key(|h| (h.slot, time_sort_key(&effective_time_label(h)), h.sort_order, h.id));
    } else {
        filtered.sort_by_key(|h| (time_sort_key(&effective_time_label(h)), h.sort_order, h.id));
    }

    let (note_mood, note_text) = state
        .daily_notes
        .get(&sel_day)
        .cloned()
        .unwrap_or((0, String::new()));
    window.set_daily_mood(note_mood);
    window.set_daily_note(SharedString::from(note_text));

    let active_note_day = if state.note_edit_day != 0 {
        state.note_edit_day
    } else {
        sel_day
    };
    let active_note_prefix = if active_note_day == today {
        "Today · "
    } else {
        ""
    };
    window.set_note_edit_date_label(SharedString::from(format!(
        "{active_note_prefix}{}",
        format_short_date(active_note_day)
    )));

    let note_history: Vec<NoteHistoryItem> = state
        .daily_notes
        .iter()
        .rev()
        .filter(|(_, (m, text))| *m > 0 || !text.trim().is_empty())
        .map(|(&day, (m, text))| NoteHistoryItem {
            day_str: SharedString::from(format_epoch_day(day)),
            date_label: SharedString::from(if day == today {
                format!("Today · {}", format_short_date(day))
            } else if day == today - 1 {
                format!("Yesterday · {}", format_short_date(day))
            } else {
                format_short_date(day)
            }),
            mood: *m,
            mood_label: SharedString::from(if *m > 0 { mood_name(*m) } else { "Note" }),
            note: SharedString::from(text.as_str()),
            is_selected: day == active_note_day,
        })
        .collect();
    window.set_note_history(ModelRc::new(VecModel::from(note_history)));

    // Sync Settings toggles
    window.set_haptics_enabled(state.haptics_enabled);
    window.set_reminders_enabled(state.reminders_enabled);
    window.set_water_reminders_enabled(state.water_reminders_enabled);
    window.set_show_streaks(state.show_streaks);
    window.set_show_daily_note(state.show_daily_note);
    window.set_group_by_slot(state.group_by_slot);
    window.set_total_count(total);
    window.set_habits(ModelRc::new(VecModel::from(build_items(filtered))));
}

#[cfg(target_os = "android")]
#[unsafe(export_name = "_ZNSt6__ndk113__hash_memoryEPKvm")]
pub unsafe extern "C" fn ndk_hash_memory(ptr: *const u8, len: usize) -> usize {
    let bytes = if ptr.is_null() || len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(ptr, len) }
    };
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash as usize
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    let save_path = app.internal_data_path().map(|p| p.join("habits_v2.tsv"));
    let app_handle = app.clone();
    slint::android::init(app).expect("Failed to initialize Slint Android backend");

    let window = MainWindow::new().expect("Failed to create MainWindow");
    let tz_offset = get_android_utc_offset_secs(Some(&app_handle));
    LOCAL_TZ_OFFSET_SECS.store(tz_offset, Ordering::Relaxed);
    let today = today_epoch_day();
    let (initial_habits, dark_mode, daily_notes, (haptics_enabled, reminders_enabled, water_reminders_enabled, show_streaks, show_daily_note, onboarding_done, group_by_slot), extra) = load_state(save_path.as_deref(), today);
    let mut extra = extra;
    extra.default_tab = 0; // Always start on Today
    extra.week_start_sun = get_android_week_start_sun(Some(&app_handle));
    let last_backup_label = get_android_last_backup(Some(&app_handle));
    let last_disk_mtime = file_mtime(save_path.as_deref());
    // Sync loaded TSV reminder prefs to Android immediately (covers freshly imported backups).
    set_android_reminder_flag(Some(&app_handle), "setRemindersEnabled", reminders_enabled);
    set_android_reminder_flag(Some(&app_handle), "setWaterRemindersEnabled", water_reminders_enabled);
    set_android_quiet_hours(
        Some(&app_handle),
        extra.quiet_hours_enabled,
        extra.quiet_start_hour,
        extra.quiet_end_hour,
    );
    set_android_daily_summary(
        Some(&app_handle),
        extra.daily_summary_enabled,
        extra.daily_summary_hour,
    );
    let next_id = initial_habits.iter().map(|h| h.id).max().unwrap_or(0) + 1;
    let (cal_year, cal_month, _) = format_epoch_day_parts(today);

    let state = Rc::new(RefCell::new(AppState {
        habits: initial_habits,
        next_id,
        active_filter: 0,
        category_filter: -1,
        search_query: String::new(),
        dark_mode,
        group_by_slot,
        heatmap_expanded: false,
        graph_days: 7,
        selected_day: today,
        last_today: today,
        selected_cal_day: 0,
        note_edit_day: 0,
        cal_year,
        cal_month,
        last_deleted: Vec::new(),
        stats_dirty: true,
        daily_notes,
        haptics_enabled,
        reminders_enabled,
        water_reminders_enabled,
        show_streaks,
        show_daily_note,
        onboarding_done,
        extra,
        last_backup_label,
        last_disk_mtime,
        new_days_mask: 0x7f,
        edit_days_mask: 0x7f,
        save_path,
        toast_timer: None,
        backup_timer: None,
        milestone_timer: None,
        input_error_timer: None,
        android_app: Some(app_handle),
    }));

    sync_ui(&window, &mut state.borrow_mut());

    // Welcome screen / Splash initialization
    window.set_is_first_launch(!onboarding_done);
    window.set_show_welcome(true);
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_finish_onboarding(move || {
            {
                let mut st = state.borrow_mut();
                st.onboarding_done = true;
                let app_ref = st.android_app.clone();
                save_and_stamp(&mut st);
                call_void_method(app_ref.as_ref(), "requestNotificationPermissionDelayed");
            }
            if let Some(w) = weak.upgrade() {
                w.set_is_first_launch(false);
                w.set_show_welcome(false);
            }
        });
    }

    // Settings toggles
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_haptics(move || {
            {
                let mut st = state.borrow_mut();
                st.haptics_enabled = !st.haptics_enabled;
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_reminders(move || {
            {
                let mut st = state.borrow_mut();
                st.reminders_enabled = !st.reminders_enabled;
                let en = st.reminders_enabled;
                let app_ref = st.android_app.clone();
                set_android_reminder_flag(app_ref.as_ref(), "setRemindersEnabled", en);
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_water_reminders(move || {
            {
                let mut st = state.borrow_mut();
                st.water_reminders_enabled = !st.water_reminders_enabled;
                let en = st.water_reminders_enabled;
                let app_ref = st.android_app.clone();
                set_android_reminder_flag(app_ref.as_ref(), "setWaterRemindersEnabled", en);
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_show_streaks(move || {
            {
                let mut st = state.borrow_mut();
                st.show_streaks = !st.show_streaks;
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_show_daily_note(move || {
            {
                let mut st = state.borrow_mut();
                st.show_daily_note = !st.show_daily_note;
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_reset_today(move || {
            {
                let mut st = state.borrow_mut();
                reload_if_modified_externally(&mut st);
                let t = today_epoch_day();
                for h in st.habits.iter_mut() {
                    h.progress.remove(&t);
                    h.skipped.remove(&t);
                }
                st.stats_dirty = true;
                save_and_stamp(&mut st);
                st.last_disk_mtime = file_mtime(st.save_path.as_deref());
                if st.haptics_enabled {
                    trigger_haptic(st.android_app.as_ref());
                }
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_clear_all_data(move || {
            {
                let mut st = state.borrow_mut();
                let app_ref = st.android_app.clone();
                for h in st.habits.iter() {
                    cancel_habit_alarm(app_ref.as_ref(), h.id);
                }
                st.habits.clear();
                st.daily_notes.clear();
                st.selected_cal_day = 0;
                st.last_deleted.clear();
                st.toast_timer = None;
                st.stats_dirty = true;
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                w.set_show_undo(false);
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Search habits live filter
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_set_search_query(move |q| {
            state.borrow_mut().search_query = q.to_string();
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Group habits by time slot (MORNING / AFTERNOON / EVENING / ANYTIME)
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_group_by_slot(move || {
            {
                let mut st = state.borrow_mut();
                st.group_by_slot = !st.group_by_slot;
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Share formatted Stats report via Android Share Sheet
    {
        let state = Rc::clone(&state);
        window.on_share_stats(move || {
            let st = state.borrow();
            let t = today_epoch_day();
            let (yr, _, _) = format_epoch_day_parts(t);
            let total = st.habits.len() as i32;
            let done = st.habits.iter().filter(|h| h.is_completed_today(t)).count() as i32;
            let pct = calc_percent(done, total);
            let best = st
                .habits
                .iter()
                .map(|h| h.current_streak_with_freeze(t, st.extra.streak_freeze))
                .max()
                .unwrap_or(0);
            let checkins: i32 = st.habits.iter().map(|h| h.total_checkins() as i32).sum();
            let mut report = format!(
                "Improved Habit Tracker — {} ({yr})\nToday: {done}/{total} ({pct}%)\nBest Streak: {best}d | Total Check-ins: {checkins}\n\nHabits:\n",
                format_short_date(t)
            );
            for h in st.habits.iter() {
                let s = h.current_streak_with_freeze(t, st.extra.streak_freeze);
                let mark = if h.is_completed_today(t) { "[x]" } else { "[ ]" };
                report.push_str(&format!("{mark} {} ({}d streak)\n", h.title, s));
            }
            share_stats_text(st.android_app.as_ref(), &report);
        });
    }

    // Settings: Share TSV via Android Share Sheet
    {
        let state = Rc::clone(&state);
        window.on_share_backup(move || {
            let st = state.borrow();
            save_state_ref(&st);
            call_void_method(st.android_app.as_ref(), "shareBackupTsv");
        });
    }

    // Settings: Purge all history & notes while keeping habit definitions intact
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_purge_history(move || {
            {
                let mut st = state.borrow_mut();
                reload_if_modified_externally(&mut st);
                for h in st.habits.iter_mut() {
                    h.progress.clear();
                    h.skipped.clear();
                }
                st.daily_notes.clear();
                st.selected_cal_day = 0;
                st.stats_dirty = true;
                save_and_stamp(&mut st);
                st.last_disk_mtime = file_mtime(st.save_path.as_deref());
                if st.haptics_enabled {
                    trigger_haptic(st.android_app.as_ref());
                }
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Settings: Export / Import TSV backup via Android Storage Access Framework
    {
        let state = Rc::clone(&state);
        window.on_export_backup(move || {
            let st = state.borrow();
            save_state_ref(&st);
            call_void_method(st.android_app.as_ref(), "exportBackupTsv");
        });
    }
    {
        let state = Rc::clone(&state);
        window.on_import_backup(move || {
            let st = state.borrow();
            call_void_method(st.android_app.as_ref(), "importBackupTsv");
        });
    }

    // Refresh Stats models lazily whenever user switches to the Stats tab
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_stats_opened(move || {
            {
                let mut st = state.borrow_mut();
                reload_if_modified_externally(&mut st);
                let app_ref = st.android_app.clone();
                st.last_backup_label = get_android_last_backup(app_ref.as_ref());
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Toggle dark / light monochrome theme
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_theme(move || {
            {
                let mut st = state.borrow_mut();
                st.dark_mode = !st.dark_mode;
                st.stats_dirty = true;
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Toggle 28-day heatmap card
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_heatmap(move || {
            {
                let mut st = state.borrow_mut();
                st.heatmap_expanded = !st.heatmap_expanded;
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Set Stats range: 7, 14, 30, or 0 (All)
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_set_graph_days(move |days| {
            {
                let mut st = state.borrow_mut();
                st.graph_days = match days {
                    14 | 30 | 0 => days,
                    _ => 7,
                };
                st.stats_dirty = true;
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Toggle 7D / 14D Daily Graph range (kept for compatibility)
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_graph_days(move || {
            {
                let mut st = state.borrow_mut();
                st.graph_days = if st.graph_days == 7 { 14 } else { 7 };
                st.stats_dirty = true;
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Calendar day tap -> show that day's habits and completion inside Stats
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_select_calendar_date(move |date_str| {
            let mut parts = date_str.split('-');
            if let (Some(ys), Some(ms), Some(ds)) = (parts.next(), parts.next(), parts.next()) {
                if let (Ok(y), Ok(m), Ok(d)) =
                    (ys.parse::<i64>(), ms.parse::<u64>(), ds.parse::<u64>())
                {
                    let target = days_from_civil(y, m, d);
                    let today = today_epoch_day();
                    if target <= today {
                        let mut st = state.borrow_mut();
                        st.selected_cal_day = target;
                        st.stats_dirty = true;
                        if let Some(w) = weak.upgrade() {
                            sync_ui(&w, &mut st);
                        }
                    } else {
                        let mut st = state.borrow_mut();
                        st.selected_cal_day = 0;
                        st.stats_dirty = true;
                        if let Some(w) = weak.upgrade() {
                            sync_ui(&w, &mut st);
                            w.set_selected_day_label(SharedString::from(format!(
                                "{date_str}  ·  Upcoming"
                            )));
                        }
                    }
                }
            }
        });
    }

    // Jump from Monthly Calendar straight to Timeline view for that exact past/today date
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_open_calendar_date(move |date_str| {
            let mut parts = date_str.split('-');
            if let (Some(ys), Some(ms), Some(ds)) = (parts.next(), parts.next(), parts.next()) {
                if let (Ok(y), Ok(m), Ok(d)) =
                    (ys.parse::<i64>(), ms.parse::<u64>(), ds.parse::<u64>())
                {
                    let target = days_from_civil(y, m, d);
                    let today = today_epoch_day();
                    if target <= today {
                        state.borrow_mut().selected_day = target;
                        state.borrow_mut().stats_dirty = true;
                        if let Some(w) = weak.upgrade() {
                            w.set_show_stats(false);
                            sync_ui(&w, &mut state.borrow_mut());
                            w.set_week_scroll_seq(w.get_week_scroll_seq() + 1);
                        }
                    }
                }
            }
        });
    }

    // Calendar month navigation
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_prev_month(move || {
            {
                let mut st = state.borrow_mut();
                if st.cal_month == 1 {
                    st.cal_month = 12;
                    st.cal_year -= 1;
                } else {
                    st.cal_month -= 1;
                }
                st.stats_dirty = true;
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_next_month(move || {
            {
                let mut st = state.borrow_mut();
                if st.cal_month == 12 {
                    st.cal_month = 1;
                    st.cal_year += 1;
                } else {
                    st.cal_month += 1;
                }
                st.stats_dirty = true;
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Add habit (with custom time, target tap count, category & frequency)
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_add_habit(move |raw_text, raw_time, target, category, freq| {
            let title = raw_text.trim().to_string();
            let title_lower = title.to_ascii_lowercase();
            let is_dup = !title.is_empty()
                && state
                    .borrow()
                    .habits
                    .iter()
                    .any(|h| h.title.trim().to_ascii_lowercase() == title_lower);
            if title.is_empty() || is_dup {
                if let Some(w) = weak.upgrade() {
                    let msg = if title.is_empty() {
                        "Enter a habit name"
                    } else {
                        "Habit already exists"
                    };
                    w.set_input_error_msg(SharedString::from(msg));
                    w.set_input_error(true);
                    let weak_timer = w.as_weak();
                    let timer = Timer::default();
                    timer.start(TimerMode::SingleShot, Duration::from_millis(2200), move || {
                        if let Some(win) = weak_timer.upgrade() {
                            win.set_input_error(false);
                            win.set_input_error_msg(SharedString::from(""));
                        }
                    });
                    state.borrow_mut().input_error_timer = Some(timer);
                }
                return;
            }
            let custom_time = sanitize_custom_time(&raw_time);
            let clean_target = target.clamp(1, 10);
            let clean_cat = category.clamp(0, (CATEGORIES.len() - 1) as i32);
            let clean_freq = freq.clamp(0, (FREQS.len() - 1) as i32);
            {
                let mut st = state.borrow_mut();
                let id = st.next_id;
                st.next_id += 1;
                let days_mask = if clean_freq == 3 {
                    st.new_days_mask.max(1)
                } else {
                    0x7f
                };
                st.new_days_mask = 0x7f;
                st.habits.push(Habit {
                    id,
                    title: title.clone(),
                    category: clean_cat,
                    slot: infer_slot_from_time(&custom_time),
                    custom_time: custom_time.clone(),
                    freq: clean_freq,
                    days_mask,
                    target: clean_target,
                    custom_icon: -1,
                    sort_order: id,
                    progress: BTreeMap::new(),
                    skipped: BTreeSet::new(),
                });
                st.stats_dirty = true;
                save_and_stamp(&mut st);
                st.last_disk_mtime = file_mtime(st.save_path.as_deref());
                if !custom_time.is_empty() && st.reminders_enabled {
                    sync_habit_alarm(st.android_app.as_ref(), id, &title, &custom_time);
                }
                if st.haptics_enabled {
                    trigger_haptic(st.android_app.as_ref());
                }
            }
            if let Some(w) = weak.upgrade() {
                w.set_new_habit_text(SharedString::from(""));
                w.set_new_habit_time(SharedString::from(""));
                w.set_new_habit_time_display(SharedString::from("Any time"));
                w.set_new_habit_target(1);
                w.set_new_habit_category(0);
                w.set_new_habit_freq(0);
                w.set_new_days_mask(0x7f);
                w.set_input_error(false);
                w.set_input_error_msg(SharedString::from(""));
                w.set_show_add(false);
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Toggle Skip / Rest day for the currently selected day
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_skip(move |id| {
            let mut now_skipped = false;
            {
                let mut st = state.borrow_mut();
                let sel_day = st.selected_day;
                if sel_day > today_epoch_day() {
                    return;
                }
                if let Some(h) = st.habits.iter_mut().find(|h| h.id == id) {
                    if h.skipped.contains(&sel_day) {
                        h.skipped.remove(&sel_day);
                        now_skipped = false;
                    } else {
                        h.skipped.insert(sel_day);
                        h.progress.remove(&sel_day);
                        now_skipped = true;
                    }
                    st.stats_dirty = true;
                save_and_stamp(&mut st);
                }
            }
            if let Some(w) = weak.upgrade() {
                w.set_edit_skipped(now_skipped);
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Reorder habit up (-1) or down (+1) among habits sharing the same effective time
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_move_habit(move |id, dir| {
            {
                let mut st = state.borrow_mut();
                let target_time = st
                    .habits
                    .iter()
                    .find(|h| h.id == id)
                    .map(|h| effective_time_label(h));
                if let Some(tt) = target_time {
                    let mut group: Vec<(usize, i32, i32)> = st
                        .habits
                        .iter()
                        .enumerate()
                        .filter(|(_, h)| effective_time_label(h) == tt)
                        .map(|(idx, h)| (idx, h.sort_order, h.id))
                        .collect();
                    group.sort_by_key(|&(_, ord, hid)| (ord, hid));
                    if let Some(pos) = group.iter().position(|&(_, _, hid)| hid == id) {
                        let new_pos = if dir < 0 {
                            pos.saturating_sub(1)
                        } else {
                            (pos + 1).min(group.len().saturating_sub(1))
                        };
                        if new_pos != pos {
                            let idx_a = group[pos].0;
                            let idx_b = group[new_pos].0;
                            let ord_a = st.habits[idx_a].sort_order;
                            let ord_b = st.habits[idx_b].sort_order;
                            if ord_a == ord_b {
                                // Only normalize when tied so existing distinct sort_order values are untouched.
                                for (p, &(idx, _, _)) in group.iter().enumerate() {
                                    st.habits[idx].sort_order = p as i32;
                                }
                            }
                            let tmp = st.habits[idx_a].sort_order;
                            st.habits[idx_a].sort_order = st.habits[idx_b].sort_order;
                            st.habits[idx_b].sort_order = tmp;
                            save_and_stamp(&mut st);
                        }
                    }
                }
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Save Daily Note / Mood log for the currently selected day
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_open_note_sheet(move || {
            let (m, text) = {
                let mut st = state.borrow_mut();
                let target = st.selected_day;
                st.note_edit_day = target;
                st.daily_notes
                    .get(&target)
                    .cloned()
                    .unwrap_or((0, String::new()))
            };
            if let Some(w) = weak.upgrade() {
                let has_entry = m > 0 || !text.trim().is_empty();
                w.set_edit_mood(m);
                w.set_edit_note_text(SharedString::from(text));
                w.set_note_composer_open(!has_entry);
                sync_ui(&w, &mut state.borrow_mut());
                w.set_show_note_modal(true);
            }
        });
    }

    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_select_note_day(move |date_str| {
            let Some(target) = parse_epoch_day(date_str.as_str()) else {
                return;
            };
            let (m, text) = {
                let mut st = state.borrow_mut();
                st.note_edit_day = target;
                st.daily_notes
                    .get(&target)
                    .cloned()
                    .unwrap_or((0, String::new()))
            };
            if let Some(w) = weak.upgrade() {
                w.set_edit_mood(m);
                w.set_edit_note_text(SharedString::from(text));
                w.set_note_composer_open(true);
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_delete_note_day(move |date_str| {
            let Some(target) = parse_epoch_day(date_str.as_str()) else {
                return;
            };
            let cleared_active = {
                let mut st = state.borrow_mut();
                st.daily_notes.remove(&target);
                st.stats_dirty = true;
                save_and_stamp(&mut st);
                st.last_disk_mtime = file_mtime(st.save_path.as_deref());
                let active = if st.note_edit_day != 0 {
                    st.note_edit_day
                } else {
                    st.selected_day
                };
                active == target
            };
            if let Some(w) = weak.upgrade() {
                if cleared_active {
                    w.set_edit_mood(0);
                    w.set_edit_note_text(SharedString::from(""));
                }
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_save_daily_note(move |mood, raw_note| {
            {
                let mut st = state.borrow_mut();
                let target_day = if st.note_edit_day != 0 {
                    st.note_edit_day
                } else {
                    st.selected_day
                };
                let clean = raw_note.trim().to_string();
                let m = mood.clamp(0, 4);
                if m == 0 && clean.is_empty() {
                    st.daily_notes.remove(&target_day);
                } else {
                    st.daily_notes.insert(target_day, (m, clean));
                }
                st.stats_dirty = true;
                save_and_stamp(&mut st);
                st.last_disk_mtime = file_mtime(st.save_path.as_deref());
                if st.haptics_enabled {
                    trigger_haptic(st.android_app.as_ref());
                }
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Select day from the week strip
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_select_day(move |day_offset| {
            let today = today_epoch_day();
            state.borrow_mut().selected_day = today + day_offset as i64;
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Increment multi-step tap count (e.g. 0->1->2->3->4->0) or toggle 0<->1 for normal habits
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_habit(move |id| {
            let mut celebration: Option<String> = None;
            {
                let mut st = state.borrow_mut();
                reload_if_modified_externally(&mut st);
                roll_day_if_needed(&mut st);
                let target_day = st.selected_day;
                let today = today_epoch_day();
                let app_ref = st.android_app.clone();
                let freeze = st.extra.streak_freeze;
                let mut completed_now_title: Option<(String, i32)> = None;
                let due_count_before = st.habits.iter().filter(|h| h.is_due_on(target_day)).count();
                let was_all_done = due_count_before > 0
                    && st
                        .habits
                        .iter()
                        .filter(|h| h.is_due_on(target_day))
                        .all(|h| h.is_completed_today(target_day));
                if let Some(h) = st.habits.iter_mut().find(|h| h.id == id) {
                    h.skipped.remove(&target_day);
                    let cur = h.count_on(target_day);
                    let goal = h.target.max(1);
                    if cur >= goal {
                        h.progress.remove(&target_day);
                    } else {
                        let next_c = cur + 1;
                        h.progress.insert(target_day, next_c);
                        if next_c >= goal {
                            let s = h.current_streak_with_freeze(today, freeze);
                            completed_now_title = Some((h.title.clone(), s));
                        }
                    }
                    st.stats_dirty = true;
                    save_and_stamp(&mut st);
                    st.last_disk_mtime = file_mtime(st.save_path.as_deref());
                    if st.haptics_enabled {
                        trigger_haptic(app_ref.as_ref());
                    }
                }
                let due_count_after = st.habits.iter().filter(|h| h.is_due_on(target_day)).count();
                let is_all_done = due_count_after > 0
                    && st
                        .habits
                        .iter()
                        .filter(|h| h.is_due_on(target_day))
                        .all(|h| h.is_completed_today(target_day));
                if target_day == today && is_all_done && !was_all_done {
                    celebration = Some(format!(
                        "All {due_count_after} due habits completed today!"
                    ));
                } else if let Some((title, streak)) = completed_now_title {
                    if matches!(streak, 7 | 14 | 30 | 60 | 100 | 365) {
                        celebration = Some(format!("{streak}-day streak on {title}!"));
                    }
                }
            }
            if let Some(w) = weak.upgrade() {
                if let Some(msg) = celebration {
                    w.set_milestone_label(SharedString::from(msg));
                    w.set_show_milestone(true);
                    let weak_m = w.as_weak();
                    let timer = Timer::default();
                    timer.start(TimerMode::SingleShot, Duration::from_millis(3200), move || {
                        if let Some(win) = weak_m.upgrade() {
                            win.set_show_milestone(false);
                        }
                    });
                    state.borrow_mut().milestone_timer = Some(timer);
                }
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Delete habit with multi-step Undo toast (5s)
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_delete_habit(move |id| {
            let undo_text: Option<String>;
            {
                let mut st = state.borrow_mut();
                if let Some(idx) = st.habits.iter().position(|h| h.id == id) {
                    let removed = st.habits.remove(idx);
                    cancel_habit_alarm(st.android_app.as_ref(), removed.id);
                    if st.haptics_enabled {
                        trigger_haptic(st.android_app.as_ref());
                    }
                    let title = removed.title.clone();
                    st.last_deleted.push((idx, removed));
                    if st.last_deleted.len() > 5 {
                        st.last_deleted.remove(0);
                    }
                    let queued = st.last_deleted.len();
                    undo_text = Some(if queued > 1 {
                        format!("{title} (+{})", queued - 1)
                    } else {
                        title
                    });
                    st.stats_dirty = true;
                    save_and_stamp(&mut st);
                    st.last_disk_mtime = file_mtime(st.save_path.as_deref());
                } else {
                    undo_text = None;
                }
            }
            if let (Some(title), Some(w)) = (undo_text, weak.upgrade()) {
                w.set_undo_label(SharedString::from(title));
                w.set_show_undo(true);
                let state_timer = Rc::clone(&state);
                let weak_timer = w.as_weak();
                let timer = Timer::default();
                timer.start(TimerMode::SingleShot, Duration::from_secs(5), move || {
                    state_timer.borrow_mut().last_deleted.clear();
                    if let Some(win) = weak_timer.upgrade() {
                        win.set_show_undo(false);
                    }
                });
                state.borrow_mut().toast_timer = Some(timer);
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Undo delete (restores most recent item from queue)
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_undo_delete(move || {
            let remaining_label: Option<String>;
            {
                let mut st = state.borrow_mut();
                if let Some((idx, habit)) = st.last_deleted.pop() {
                    let insert_at = idx.min(st.habits.len());
                    if !habit.custom_time.is_empty() && st.reminders_enabled {
                        sync_habit_alarm(
                            st.android_app.as_ref(),
                            habit.id,
                            &habit.title,
                            &habit.custom_time,
                        );
                    }
                    st.habits.insert(insert_at, habit);
                    if st.haptics_enabled {
                        trigger_haptic(st.android_app.as_ref());
                    }
                    st.stats_dirty = true;
                    save_and_stamp(&mut st);
                    st.last_disk_mtime = file_mtime(st.save_path.as_deref());
                }
                let queued = st.last_deleted.len();
                remaining_label = st.last_deleted.last().map(|(_, h)| {
                    if queued > 1 {
                        format!("{} (+{})", h.title, queued - 1)
                    } else {
                        h.title.clone()
                    }
                });
                if remaining_label.is_none() {
                    st.toast_timer = None;
                }
            }
            if let Some(w) = weak.upgrade() {
                if let Some(lbl) = remaining_label {
                    w.set_undo_label(SharedString::from(lbl));
                    w.set_show_undo(true);
                } else {
                    w.set_show_undo(false);
                }
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Open Habit Quick Info Sheet (30-day mini calendar + consistency + Streak Freeze info)
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_open_habit_info(move |id| {
            let today = today_epoch_day();
            let (found, freeze) = {
                let st = state.borrow();
                (
                    st.habits.iter().find(|h| h.id == id).cloned(),
                    st.extra.streak_freeze,
                )
            };
            if let (Some(h), Some(w)) = (found, weak.upgrade()) {
                let cat_lbl = CATEGORIES
                    .get(h.category as usize)
                    .copied()
                    .unwrap_or("GENERAL");
                let freq_lbl = FREQS.get(h.freq as usize).copied().unwrap_or("DAILY");
                let time_lbl = format_12h_inline(&h.custom_time);
                let subtitle = format!("{cat_lbl}  ·  {freq_lbl}  ·  {time_lbl}");
                let icon_id = if h.custom_icon >= 0 {
                    h.custom_icon
                } else {
                    pick_icon_id(&h.title, h.category)
                };
                let color_id = if h.custom_icon >= 0 {
                    -1
                } else {
                    pick_color_id(&h.title)
                };

                let mut due_30 = 0i32;
                let mut done_30 = 0i32;
                let mut days_vec = Vec::with_capacity(30);
                for offset in (0..30).rev() {
                    let day = today - offset;
                    let (_, _, dom) = format_epoch_day_parts(day);
                    let status = if h.is_completed_today(day) {
                        due_30 += 1;
                        done_30 += 1;
                        3
                    } else if h.is_skipped_on(day) {
                        2
                    } else if h.is_due_on(day) {
                        due_30 += 1;
                        1
                    } else {
                        0
                    };
                    days_vec.push(HabitInfoDay {
                        day_num: SharedString::from(format!("{dom}")),
                        status,
                        is_today: offset == 0,
                    });
                }

                let cur_streak = h.current_streak_with_freeze(today, freeze);
                let best_streak = h.longest_streak_in_range(today - 365, today);
                let rate_30 = calc_percent(done_30, due_30);

                w.set_info_habit_id(h.id);
                w.set_info_title(SharedString::from(h.title.as_str()));
                w.set_info_subtitle(SharedString::from(subtitle));
                w.set_info_icon_id(icon_id);
                w.set_info_color_id(color_id);
                w.set_info_streak(cur_streak);
                w.set_info_best_streak(best_streak);
                w.set_info_rate_30(rate_30);
                w.set_info_total(h.total_checkins() as i32);
                w.set_info_freeze_on(freeze);
                w.set_info_days(ModelRc::new(VecModel::from(days_vec)));
                w.set_show_habit_info(true);
            }
        });
    }

    // Open Edit modal (with per-habit stats + target + manual icon/color picker)
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_open_edit(move |id| {
            let today = today_epoch_day();
            let found = state.borrow().habits.iter().find(|h| h.id == id).cloned();
            if let (Some(h), Some(w)) = (found, weak.upgrade()) {
                let done_28 = (0..28)
                    .filter(|offset| h.is_completed_today(today - offset))
                    .count() as i32;
                let rate_28 = calc_percent(done_28, 28);
                w.set_edit_id(h.id);
                w.set_edit_title(SharedString::from(h.title.as_str()));
                w.set_edit_category(h.category);
                w.set_edit_slot(h.slot);
                w.set_edit_time(SharedString::from(h.custom_time.as_str()));
                w.set_edit_time_display(SharedString::from(format_12h_inline(&h.custom_time)));
                w.set_edit_freq(h.freq);
                w.set_edit_days_mask(h.days_mask as i32);
                state.borrow_mut().edit_days_mask = h.days_mask;
                w.set_edit_target(h.target.max(1));
                w.set_edit_icon(h.custom_icon);
                let sel_day = state.borrow().selected_day;
                let freeze = state.borrow().extra.streak_freeze;
                w.set_edit_streak(h.current_streak_with_freeze(today, freeze));
                w.set_edit_total(h.total_checkins() as i32);
                w.set_edit_rate_28(rate_28);
                w.set_edit_skipped(h.is_skipped_on(sel_day));
                w.set_confirm_delete_habit(false);
                w.set_edit_error(false);
                w.set_edit_error_msg(SharedString::from(""));
                w.set_show_edit(true);
            }
        });
    }

    // Save Edit modal
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_save_edit(move |id, raw_title, category, slot, raw_time, freq, target, custom_icon| {
            let title = raw_title.trim().to_string();
            let title_lower = title.to_ascii_lowercase();
            let is_dup = !title.is_empty()
                && state
                    .borrow()
                    .habits
                    .iter()
                    .any(|h| h.id != id && h.title.trim().to_ascii_lowercase() == title_lower);
            if title.is_empty() || is_dup {
                if let Some(w) = weak.upgrade() {
                    let msg = if title.is_empty() {
                        "Enter a habit name"
                    } else {
                        "Habit already exists"
                    };
                    w.set_edit_error_msg(SharedString::from(msg));
                    w.set_edit_error(true);
                    let weak_timer = w.as_weak();
                    let timer = Timer::default();
                    timer.start(TimerMode::SingleShot, Duration::from_millis(2200), move || {
                        if let Some(win) = weak_timer.upgrade() {
                            win.set_edit_error(false);
                            win.set_edit_error_msg(SharedString::from(""));
                        }
                    });
                    state.borrow_mut().input_error_timer = Some(timer);
                }
                return;
            }
            let custom_time = sanitize_custom_time(&raw_time);
            {
                let mut st = state.borrow_mut();
                let edit_mask = st.edit_days_mask;
                if let Some(h) = st.habits.iter_mut().find(|h| h.id == id) {
                    h.title = title.clone();
                    h.category = category.clamp(0, (CATEGORIES.len() - 1) as i32);
                    h.slot = slot.clamp(0, (SLOTS.len() - 1) as i32);
                    h.custom_time = custom_time.clone();
                    h.freq = freq.clamp(0, (FREQS.len() - 1) as i32);
                    h.days_mask = if h.freq == 3 {
                        edit_mask.max(1)
                    } else {
                        0x7f
                    };
                    h.target = target.clamp(1, 10);
                    h.custom_icon = custom_icon.clamp(-1, 8);
                    let app_ref = st.android_app.clone();
                    let rem_on = st.reminders_enabled;
                    st.stats_dirty = true;
                    save_and_stamp(&mut st);
                    st.last_disk_mtime = file_mtime(st.save_path.as_deref());
                    if rem_on || custom_time.is_empty() {
                        sync_habit_alarm(app_ref.as_ref(), id, &title, &custom_time);
                    }
                    if st.haptics_enabled {
                        trigger_haptic(app_ref.as_ref());
                    }
                }
            }
            if let Some(w) = weak.upgrade() {
                w.set_edit_error(false);
                w.set_edit_error_msg(SharedString::from(""));
                w.set_show_edit(false);
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Open visual AM/PM Time Picker (target: 0 = Add modal, 1 = Edit modal)
    {
        let weak = window.as_weak();
        window.on_open_time_picker(move |for_edit| {
            if let Some(w) = weak.upgrade() {
                let raw = if for_edit == 1 {
                    w.get_edit_time().to_string()
                } else {
                    w.get_new_habit_time().to_string()
                };
                let (h12, m, is_pm) = parse_24h_to_12h(&raw);
                w.set_tp_for_edit(for_edit);
                w.set_tp_hour(h12);
                w.set_tp_minute(m);
                w.set_tp_is_pm(is_pm);
                w.set_show_time_picker(true);
            }
        });
    }

    // Apply picked AM/PM time (or clear to Any time)
    {
        let weak = window.as_weak();
        window.on_apply_time_picker(move |clear| {
            if let Some(w) = weak.upgrade() {
                let (raw, display) = if clear {
                    (String::new(), "Any time".to_string())
                } else {
                    let h24 = format_12h_to_24h(w.get_tp_hour(), w.get_tp_minute(), w.get_tp_is_pm());
                    let disp = format_12h_inline(&h24);
                    (h24, disp)
                };
                if w.get_tp_for_edit() == 1 {
                    w.set_edit_time(SharedString::from(raw));
                    w.set_edit_time_display(SharedString::from(display));
                } else {
                    w.set_new_habit_time(SharedString::from(raw));
                    w.set_new_habit_time_display(SharedString::from(display));
                }
                w.set_show_time_picker(false);
            }
        });
    }

    // Toggle a weekday bit (0=Mon..6=Sun) for Custom frequency in Add (0) or Edit (1) modal
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_custom_day(move |for_edit, day_idx| {
            if !(0..7).contains(&day_idx) {
                return;
            }
            let bit = 1u8 << (day_idx as usize);
            let new_mask = {
                let mut st = state.borrow_mut();
                let cur = if for_edit == 1 {
                    st.edit_days_mask
                } else {
                    st.new_days_mask
                };
                let toggled = cur ^ bit;
                // Keep at least 1 day selected so the habit is always due on some day.
                let next = if toggled == 0 { cur } else { toggled };
                if for_edit == 1 {
                    st.edit_days_mask = next;
                } else {
                    st.new_days_mask = next;
                }
                next
            };
            if let Some(w) = weak.upgrade() {
                if for_edit == 1 {
                    w.set_edit_days_mask(new_mask as i32);
                } else {
                    w.set_new_days_mask(new_mask as i32);
                }
            }
        });
    }

    // Status Filter tabs
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_set_filter(move |filter| {
            state.borrow_mut().active_filter = filter;
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Category Filter chips
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_set_category_filter(move |cat| {
            state.borrow_mut().category_filter = cat;
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // --- New Settings callbacks ---
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_save_user_name(move |raw| {
            {
                let mut st = state.borrow_mut();
                st.extra.user_name = raw.trim().chars().take(24).collect();
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_set_default_tab(move |tab| {
            {
                let mut st = state.borrow_mut();
                st.extra.default_tab = tab.clamp(0, 1);
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_week_start(move || {
            {
                let mut st = state.borrow_mut();
                st.extra.week_start_sun = !st.extra.week_start_sun;
                st.stats_dirty = true;
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_show_search(move || {
            {
                let mut st = state.borrow_mut();
                st.extra.show_search = !st.extra.show_search;
                if !st.extra.show_search {
                    st.search_query.clear();
                }
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_streak_freeze(move || {
            {
                let mut st = state.borrow_mut();
                st.extra.streak_freeze = !st.extra.streak_freeze;
                st.stats_dirty = true;
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_quiet_hours(move || {
            {
                let mut st = state.borrow_mut();
                st.extra.quiet_hours_enabled = !st.extra.quiet_hours_enabled;
                let en = st.extra.quiet_hours_enabled;
                let sh = st.extra.quiet_start_hour;
                let eh = st.extra.quiet_end_hour;
                let app_ref = st.android_app.clone();
                set_android_quiet_hours(app_ref.as_ref(), en, sh, eh);
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_adjust_quiet_hours(move |which, delta| {
            {
                let mut st = state.borrow_mut();
                if which == 0 {
                    st.extra.quiet_start_hour = (st.extra.quiet_start_hour + delta).rem_euclid(24);
                } else {
                    st.extra.quiet_end_hour = (st.extra.quiet_end_hour + delta).rem_euclid(24);
                }
                let en = st.extra.quiet_hours_enabled;
                let sh = st.extra.quiet_start_hour;
                let eh = st.extra.quiet_end_hour;
                let app_ref = st.android_app.clone();
                set_android_quiet_hours(app_ref.as_ref(), en, sh, eh);
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_daily_summary(move || {
            {
                let mut st = state.borrow_mut();
                st.extra.daily_summary_enabled = !st.extra.daily_summary_enabled;
                let en = st.extra.daily_summary_enabled;
                let h = st.extra.daily_summary_hour;
                let app_ref = st.android_app.clone();
                set_android_daily_summary(app_ref.as_ref(), en, h);
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_adjust_summary_hour(move |delta| {
            {
                let mut st = state.borrow_mut();
                st.extra.daily_summary_hour = (st.extra.daily_summary_hour + delta).rem_euclid(24);
                let en = st.extra.daily_summary_enabled;
                let h = st.extra.daily_summary_hour;
                let app_ref = st.android_app.clone();
                set_android_daily_summary(app_ref.as_ref(), en, h);
                save_and_stamp(&mut st);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_backup_now(move || {
            let app_ref = {
                let mut st = state.borrow_mut();
                save_and_stamp(&mut st);
                call_void_method(st.android_app.as_ref(), "backupNow");
                st.android_app.clone()
            };
            let state_t = Rc::clone(&state);
            let weak_t = weak.clone();
            let timer = Timer::default();
            timer.start(TimerMode::SingleShot, Duration::from_millis(1500), move || {
                let lbl = get_android_last_backup(app_ref.as_ref());
                state_t.borrow_mut().last_backup_label = lbl;
                if let Some(w) = weak_t.upgrade() {
                    sync_ui(&w, &mut state_t.borrow_mut());
                }
            });
            state.borrow_mut().backup_timer = Some(timer);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_restore_default_habits(move || {
            {
                let mut st = state.borrow_mut();
                if ensure_requested_habits(&mut st.habits) {
                    st.next_id = st.habits.iter().map(|h| h.id).max().unwrap_or(0) + 1;
                    st.stats_dirty = true;
                    save_and_stamp(&mut st);
                }
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    window.run().expect("Failed to run Slint event loop");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_habit(id: i32, freq: i32, target: i32) -> Habit {
        Habit {
            id,
            title: format!("Habit {id}"),
            category: 0,
            slot: 0,
            custom_time: "07:00".to_string(),
            freq,
            days_mask: 0x7f,
            target,
            custom_icon: -1,
            sort_order: id,
            progress: BTreeMap::new(),
            skipped: BTreeSet::new(),
        }
    }

    #[test]
    fn date_roundtrip_and_leap_years() {
        let cases = [(1970, 1, 1), (2000, 2, 29), (2024, 2, 29), (2026, 12, 13)];
        for (y, m, d) in cases {
            let day = days_from_civil(y, m, d);
            assert_eq!(format_epoch_day_parts(day), (y, m, d));
        }
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(weekday_mon_index(days_from_civil(2026, 12, 13)), 6); // Sunday
        assert_eq!(format_short_date(days_from_civil(2026, 12, 13)), "Sun, 13 Dec");
    }

    #[test]
    fn calc_percent_rounds_consistently() {
        assert_eq!(calc_percent(0, 14), 0);
        assert_eq!(calc_percent(11, 14), 79); // 78.57% -> 79%
        assert_eq!(calc_percent(20, 28), 71); // 71.43% -> 71%
        assert_eq!(calc_percent(14, 14), 100);
        assert_eq!(calc_percent(5, 0), 0);
    }

    #[test]
    fn sanitize_custom_time_validates_hhmm() {
        assert_eq!(sanitize_custom_time(""), "");
        assert_eq!(sanitize_custom_time("6:5"), "06:05");
        assert_eq!(sanitize_custom_time("23:59"), "23:59");
        assert_eq!(sanitize_custom_time("24:00"), "");
        assert_eq!(sanitize_custom_time("12:60"), "");
        assert_eq!(sanitize_custom_time("invalid"), "");
    }

    #[test]
    fn streak_handles_daily_weekdays_3x_and_skipped() {
        let mon = days_from_civil(2026, 12, 7);
        let tue = mon + 1;
        let wed = mon + 2;
        let thu = mon + 3;
        let fri = mon + 4;
        let sat = mon + 5;
        let sun = mon + 6;

        // Daily with a skipped day preserves streak
        let mut daily = sample_habit(1, 0, 1);
        daily.progress.insert(mon, 1);
        daily.skipped.insert(tue);
        daily.progress.insert(wed, 1);
        assert_eq!(daily.current_streak(wed), 2);

        // Weekdays habit ignores weekend rest days
        let mut wd = sample_habit(2, 1, 1);
        wd.progress.insert(thu, 1);
        wd.progress.insert(fri, 1);
        assert_eq!(wd.current_streak(sun), 2);

        // 3x/week habit preserves streak on rest days when week has >= 3 check-ins
        let mut three_x = sample_habit(3, 2, 1);
        three_x.progress.insert(mon, 1);
        three_x.progress.insert(wed, 1);
        three_x.progress.insert(fri, 1);
        assert_eq!(three_x.current_streak(sun), 3);
        assert!(three_x.is_due_on(sat));
    }

    #[test]
    fn tsv_roundtrip_preserves_order_skip_and_notes() {
        let tmp = std::env::temp_dir().join(format!(
            "improved_test_{}.tsv",
            std::process::id()
        ));
        let day = days_from_civil(2026, 12, 13);

        let mut h = sample_habit(42, 0, 4);
        h.title = "Drink 4L\tWater".to_string();
        h.sort_order = 7;
        h.progress.insert(day, 3);
        h.skipped.insert(day - 1);

        let mut notes = BTreeMap::new();
        notes.insert(day, (4, "Great day\nkeep going".to_string()));

        let extra = ExtraPrefs {
            user_name: "Rahul".to_string(),
            default_tab: 1,
            week_start_sun: true,
            show_search: false,
            streak_freeze: false,
            quiet_hours_enabled: true,
            quiet_start_hour: 23,
            quiet_end_hour: 7,
            daily_summary_enabled: true,
            daily_summary_hour: 20,
        };
        save_habits(Some(&tmp), &[h], false, &notes, (true, true, true, true, true, true, true), &extra);
        let (loaded, dark_mode, loaded_notes, loaded_prefs, loaded_extra) = load_state(Some(&tmp), day);
        assert!(loaded_prefs.6);
        assert_eq!(loaded_extra.user_name, "Rahul");
        assert_eq!(loaded_extra.default_tab, 1);
        assert!(loaded_extra.week_start_sun);
        assert!(!loaded_extra.show_search);
        assert!(!loaded_extra.streak_freeze);
        assert!(loaded_extra.quiet_hours_enabled);
        assert_eq!(loaded_extra.quiet_start_hour, 23);
        assert_eq!(loaded_extra.quiet_end_hour, 7);
        assert!(loaded_extra.daily_summary_enabled);
        assert_eq!(loaded_extra.daily_summary_hour, 20);
        let _ = fs::remove_file(&tmp);

        assert!(!dark_mode);
        let lh = loaded.iter().find(|x| x.id == 42).unwrap();
        assert_eq!(lh.title, "Drink 4L\tWater");
        assert_eq!(lh.sort_order, 7);
        assert_eq!(lh.count_on(day), 3);
        assert!(lh.is_skipped_on(day - 1));
        assert_eq!(
            loaded_notes.get(&day).cloned(),
            Some((4, "Great day\nkeep going".to_string()))
        );
    }
}

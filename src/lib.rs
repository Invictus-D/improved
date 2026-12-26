#![cfg_attr(not(target_os = "android"), allow(dead_code, unused_imports))]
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

const CATEGORIES: [&str; 5] = ["Health", "Study", "Work", "Mind", "General"];
const SLOTS: [&str; 4] = ["MORNING", "AFTERNOON", "EVENING", "ANYTIME"];
const FREQS: [&str; 6] = [
    "DAILY", "WEEKDAYS", "3X / WK", "CUSTOM", "INTERVAL", "MONTHLY",
];
mod extras;
use extras::*;
#[derive(Clone, Debug, Default)]
struct Details {
    plan: WaterPlan,
    planned_targets: BTreeMap<i64, i32>,
    serving_ml: Option<i32>,
    description: String,
    unit: String,
    reminders: Vec<String>,
    // 0 active, 1 paused and 2 archived. Preserve earlier periods across reactivation.
    status: BTreeMap<i64, i32>,
}
#[derive(Clone, Debug, Default)]
struct Options {
    compact: bool,
    amoled: bool,
    large: bool,
    reduced: bool,
    system: bool,
    manual: bool,
    collapse: bool,
    accent: i32,
    app_icon: i32,
    pins: BTreeSet<i64>,
    drafts: BTreeMap<i64, (i32, String)>,
    weekly_reviews: BTreeMap<i64, [String; 3]>,
}

#[derive(Clone, Debug)]
struct Habit {
    details: Details,
    created: i64,
    water: bool,
    sunday: bool,
    rules: BTreeMap<i64, Rule>,
    id: i32,
    title: String,
    category: i32,       // 0..=4
    slot: i32,           // 0..=3
    custom_time: String, // e.g. "06:30" or "" (falls back to slot default)
    freq: i32,           // 0=Daily, 1=Weekdays, 2=3x/wk, 3=Custom days bitmask
    days_mask: u8,       // bit 0=Mon .. bit 6=Sun (used when freq == 3; default 127)
    target: i32,         // daily goal in millilitres for water or counts for other habits
    custom_icon: i32,    // -1 = Auto keyword match, 0..=8 = manual icon/color override
    sort_order: i32,     // manual order tie-breaker for same time slot
    /// Maps UTC/IST epoch day -> completed tap count for that day.
    progress: BTreeMap<i64, i32>,
    /// Epoch days marked as Skipped / Rest day (does not break streak).
    skipped: BTreeSet<i64>,
}

mod habit_tools;
mod water;
use water::WaterPlan;
mod schedule;
use schedule::*;
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const MONTHS_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

const WEEKDAYS_SHORT: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

#[derive(Clone, Debug)]
struct ExtraPrefs {
    options: Options,
    high_water: i32,
    user_name: String,
    default_tab: i32,
    week_start_sun: bool,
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
            options: Options::default(),
            high_water: 0,
            user_name: String::new(),
            default_tab: 0,
            week_start_sun: false,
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
    streak_cache: BTreeMap<i32, i32>,
    dark_mode: bool,
    group_by_slot: bool,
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
    onboarding_done: bool,
    extra: ExtraPrefs,
    note_undo: Option<(i64, (i32, String), bool)>,
    range: Option<(i64, i64)>,
    last_backup_label: String,
    revision: u64,
    restore: u64,
    blocked: bool,
    unsaved: bool,
    new_days_mask: u8,
    edit_days_mask: u8,
    save_path: Option<PathBuf>,
    toast_timer: Option<Timer>,
    milestone_timer: Option<Timer>,
    checkin_undo: Option<(i32, i64, Option<i32>, bool)>,
    checkin_undo_timer: Option<Timer>,
    input_error_timer: Option<Timer>,
    #[cfg(target_os = "android")]
    android_app: Option<slint::android::AndroidApp>,
}

mod calendar;
mod stats;
use calendar::*;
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
    field_date(date_str)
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

mod android;
use android::*;
mod storage;
use storage::*;
fn roll_day_if_needed(st: &mut AppState) {
    roll_to(st, today_epoch_day());
}
fn roll_to(st: &mut AppState, today: i64) {
    if today != st.last_today {
        if st.selected_day == st.last_today {
            st.selected_day = today;
        }
        let (y, m, _) = format_epoch_day_parts(today);
        st.cal_year = y;
        st.cal_month = m;
        st.streak_cache.clear();
        st.last_today = today;
        st.stats_dirty = true;
    }
}

fn reload_if_modified_externally(st: &mut AppState) {
    if st.revision == version() {
        return;
    }
    let Some(path) = st.save_path.as_deref() else {
        return;
    };
    let Ok((habits, dark, notes, prefs, extra)) = read(path, today_epoch_day()) else {
        st.blocked = true;
        return;
    };
    if st.restore != imported() {
        st.last_deleted.clear();
        st.selected_cal_day = 0;
        st.range = None;
        st.graph_days = 7;
        st.note_edit_day = 0;
        st.dark_mode = dark;
        (
            st.haptics_enabled,
            st.reminders_enabled,
            st.water_reminders_enabled,
            _,
            _,
            st.onboarding_done,
            st.group_by_slot,
        ) = prefs;
        st.note_undo = None;
        st.extra = extra;
        st.restore = imported();
        st.blocked = false;
        st.unsaved = false;
        #[cfg(target_os = "android")]
        {
            set_android_reminder_flag(st.android_app.as_ref(), "setRemindersEnabled", false);
            call_void_method(st.android_app.as_ref(), "clearReminderMoves");
            reconcile(st, &habits);
        }
    }
    st.next_id = st.next_id.max(st.extra.high_water + 1);
    st.streak_cache.clear();
    st.habits = habits;
    st.daily_notes = notes;
    st.stats_dirty = true;
    st.revision = version();
}
fn begin_change(st: &mut AppState) -> std::sync::MutexGuard<'static, ()> {
    let lock = writer();
    st.unsaved |= pending_error();
    #[cfg(target_os = "android")]
    if let Some(offset) = get_android_utc_offset_secs(st.android_app.as_ref()) {
        LOCAL_TZ_OFFSET_SECS.store(offset, Ordering::Relaxed);
    }
    reload_if_modified_externally(st);
    roll_day_if_needed(st);
    lock
}
fn save_state_ref(st: &AppState) -> std::io::Result<()> {
    save_habits(
        st.save_path.as_deref(),
        &st.habits,
        st.dark_mode,
        &st.daily_notes,
        (
            st.haptics_enabled,
            st.reminders_enabled,
            st.water_reminders_enabled,
            true,
            true,
            st.onboarding_done,
            st.group_by_slot,
        ),
        &st.extra,
    )
}
fn save_and_stamp(st: &mut AppState) -> bool {
    if st.stats_dirty {
        st.streak_cache.clear();
    }
    st.extra.high_water = st.next_id - 1;
    st.unsaved = st.blocked || save_state_ref(st).is_err();
    set_pending_save(st.unsaved);
    #[cfg(target_os = "android")]
    if st.unsaved {
        call_void_method(st.android_app.as_ref(), "saveFailed");
    } else {
        call_void_method(st.android_app.as_ref(), "refreshWidget");
    }
    !st.unsaved
}

fn seed_habits(_today: i64) -> Vec<Habit> {
    let mut habits = Vec::new();
    ensure_requested_habits(&mut habits, 1, _today);
    habits
}

fn ensure_requested_habits(habits: &mut Vec<Habit>, mut next_id: i32, today: i64) -> bool {
    let mut changed = false;

    let required: [(&str, i32, i32, &str, i32); 14] = [
        ("Wake Up 4am", 0, 0, "04:00", 1),
        ("Drink 4L Water", 0, 0, "07:00", 4000),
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

    for (title, category, slot, custom_time, target) in required {
        let target_lower = title.to_ascii_lowercase();
        let exists = habits
            .iter()
            .any(|h| h.title.trim().to_ascii_lowercase() == target_lower);
        if !exists && !(title == "Drink 4L Water" && habits.iter().any(|h| h.water)) {
            habits.push(Habit {
                id: next_id,
                created: today,
                water: title == "Drink 4L Water",
                rules: BTreeMap::new(),
                details: Details::default(),
                sunday: false,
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
    if t.contains("sugar")
        || t.contains("sweet")
        || t.contains("chocolate")
        || t.contains("junk")
        || t.contains("alcohol")
    {
        8 // White (No Sugar / No Junk Food / No Alcohol)
    } else if t.contains("wake")
        || t.contains("early")
        || t.contains("morning")
        || t.contains("sun")
        || t.contains("alarm")
        || t.contains("uthna")
    {
        0
    } else if t.contains("read")
        || t.contains("book")
        || t.contains("study")
        || t.contains("learn")
        || t.contains("page")
        || t.contains("padh")
        || t.contains("note")
    {
        1
    } else if t.contains("run")
        || t.contains("walk")
        || t.contains("jog")
        || t.contains("step")
        || t.contains("cardio")
        || t.contains("sprint")
    {
        2
    } else if t.contains("water")
        || t.contains("drink")
        || t.contains("hydrat")
        || t.contains("paani")
    {
        3
    } else if t.contains("gym")
        || t.contains("workout")
        || t.contains("pushup")
        || t.contains("pullup")
        || t.contains("squat")
        || t.contains("exercise")
        || t.contains("fitness")
        || t.contains("lift")
    {
        4
    } else if t.contains("meditat")
        || t.contains("yoga")
        || t.contains("breath")
        || t.contains("mind")
        || t.contains("journal")
        || t.contains("pray")
        || t.contains("calm")
        || t.contains("no sex")
        || t.contains("nofap")
    {
        5
    } else if t.contains("code")
        || t.contains("work")
        || t.contains("laptop")
        || t.contains("project")
        || t.contains("dev")
        || t.contains("trade")
        || t.contains("office")
        || t.contains("build")
    {
        6
    } else if t.contains("sleep")
        || t.contains("night")
        || t.contains("bed")
        || t.contains("rest")
        || t.contains("nap")
        || t.contains("so")
    {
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
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            if env
                .call_method(
                    &*activity,
                    jni::jni_str!("vibrateTick"),
                    jni::jni_sig!("()V"),
                    &[],
                )
                .is_err()
            {
                clear_jni_exception(env);
            }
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
            // `activity_as_ptr()` is a borrowed global ref owned by android-activity; ManuallyDrop prevents DeleteLocalRef.
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            let res = if let Some((h, m)) = parsed_time {
                let jtitle = env.new_string(title)?;
                env.call_method(
                    &*activity,
                    jni::jni_str!("scheduleHabit"),
                    jni::jni_sig!("(ILjava/lang/String;II)V"),
                    &[
                        jni::objects::JValue::Int(id),
                        jni::objects::JValue::Object(&jtitle),
                        jni::objects::JValue::Int(h),
                        jni::objects::JValue::Int(m),
                    ],
                )
            } else {
                env.call_method(
                    &*activity,
                    jni::jni_str!("cancelHabit"),
                    jni::jni_sig!("(I)V"),
                    &[jni::objects::JValue::Int(id)],
                )
            };
            if res.is_err() {
                clear_jni_exception(env);
            }
            Ok(())
        })
    });
}

#[cfg(target_os = "android")]
fn reconcile(st: &AppState, habits: &[Habit]) {
    let app = st.android_app.as_ref();
    call_void_method(app, "resetAlarms");
    set_android_reminder_flag(app, "setRemindersEnabled", st.reminders_enabled);
    set_android_reminder_flag(app, "setWaterRemindersEnabled", st.water_reminders_enabled);
    set_android_quiet_hours(
        app,
        st.extra.quiet_hours_enabled,
        st.extra.quiet_start_hour,
        st.extra.quiet_end_hour,
    );
    set_android_daily_summary(
        app,
        st.extra.daily_summary_enabled,
        st.extra.daily_summary_hour,
    );
    for h in habits {
        if h.status_on(today_epoch_day()) != 0 {
            continue;
        }
        if h.water {
            for time in h.details.plan.times(&h.details.reminders) {
                sync_habit_alarm(app, -h.id, &h.title, &time);
            }
            continue;
        }
        for (index, time) in h.details.reminders.iter().enumerate() {
            sync_habit_alarm(
                app,
                if index == 0 {
                    1_000_000_000 + h.id
                } else {
                    -1_000_000_000 - h.id
                },
                &h.title,
                time,
            );
        }
        if !h.custom_time.is_empty() {
            sync_habit_alarm(app, h.id, &h.title, &h.custom_time)
        }
    }
    call_void_method(app, "finishAlarms");
    call_void_method(app, "refreshWidget");
}

fn sync_timeline(window: &MainWindow, state: &mut AppState) {
    let today = today_epoch_day();
    let sel_day = state.selected_day;
    // Build HabitItem vec with deduplicated timeline labels
    let mut build_items = |list: Vec<&Habit>| -> Vec<HabitItem> {
        let count = list.len();
        let mut prev_time = String::new();
        let mut prev_slot: i32 = -1;
        let group_on = state.group_by_slot;
        list.into_iter()
            .enumerate()
            .map(|(idx, h)| {
                let eff_time = effective_time_label(h);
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
                    format_12h_inline(&eff_time).to_uppercase()
                };
                let rule = h.at(sel_day);
                let tap_count = h.count_on(sel_day);
                HabitItem {
                    color_id: if h.custom_icon >= 0 {
                        -1
                    } else {
                        pick_color_id(&h.title)
                    },
                    id: h.id,
                    title: SharedString::from(h.title.as_str()),
                    group_header: SharedString::from(group_header),
                    completed: tap_count >= rule.target,
                    skipped: h.is_skipped_on(sel_day),
                    tap_count,
                    target_count: rule.target,
                    step_ring_path: SharedString::from(build_step_ring_path(
                        tap_count,
                        rule.target,
                    )),
                    show_now_marker: false,
                    show_now_after: false,
                    streak: *state.streak_cache.entry(h.id).or_insert_with(|| {
                        h.current_streak_with_freeze(today, state.extra.streak_freeze)
                    }),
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
                    freq: rule.freq,
                    water: h.water,
                    serving_ml: h.details.serving_ml.unwrap_or(250),
                    unit: if h.water {
                        "ml".into()
                    } else {
                        h.details.unit.as_str().into()
                    },
                    status: h.status_on(today),
                    freq_label: if h.at(sel_day).freq == 5 {
                        format!(
                            "{}/{} this month",
                            h.period_done(sel_day, sel_day),
                            h.at(sel_day).mask
                        )
                        .into()
                    } else if h.at(sel_day).freq == 4 {
                        format!("Every {} days", h.at(sel_day).mask).into()
                    } else if h.at(sel_day).freq == 2 {
                        format!("{}/3 this week", h.weekly_done(sel_day, sel_day).min(3)).into()
                    } else {
                        FREQS
                            .get(h.at(sel_day).freq as usize)
                            .copied()
                            .unwrap_or("DAILY")
                            .into()
                    },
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
            let status = h.status_on(today);
            if status != 0 && state.active_filter != status + 3 {
                return false;
            }
            let status_ok = match state.active_filter {
                0 => !done || !state.extra.options.collapse,
                3 => h.is_skipped_on(sel_day),
                4 | 5 => status == state.active_filter - 3,
                1 => !done && h.is_due_on(sel_day) && !h.quota_met(sel_day),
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
    if state.extra.options.manual {
        filtered.sort_by_key(|h| (h.sort_order, h.id));
    } else if state.group_by_slot {
        filtered.sort_by_key(|h| {
            (
                h.slot,
                time_sort_key(&effective_time_label(h)),
                h.sort_order,
                h.id,
            )
        });
    } else {
        filtered.sort_by_key(|h| (time_sort_key(&effective_time_label(h)), h.sort_order, h.id));
    }

    // Keep visible delegates alive during quick-add so the fill animates from its previous value.
    use slint::Model;
    let rows = build_items(filtered);
    let current = window.get_habits();
    if current.row_count() == rows.len() && current.iter().zip(&rows).all(|(a, b)| a.id == b.id) {
        for (idx, row) in rows.into_iter().enumerate() {
            if current.row_data(idx).as_ref() != Some(&row) {
                current.set_row_data(idx, row);
            }
        }
    } else {
        window.set_habits(ModelRc::new(VecModel::from(rows)));
    }
}
// Keep the same seven dates visible while switching between nearby entries.
fn journal_days(active: i64, today: i64) -> std::ops::RangeInclusive<i64> {
    let end = today - (today - active).max(0) / 7 * 7;
    end - 6..=end
}

fn sync_reflections(window: &MainWindow, state: &AppState) {
    let today = today_epoch_day();
    let sel_day = state.selected_day;
    let active_note_day = if state.note_edit_day != 0 {
        state.note_edit_day
    } else {
        sel_day
    };
    let (year, month, _) = format_epoch_day_parts(active_note_day);
    window.set_note_edit_date_label(if active_note_day == today {
        "TODAY".into()
    } else {
        format_short_date(active_note_day).into()
    });
    window.set_journal_month(format!("{} {year}", MONTHS[month as usize - 1]).into());
    window.set_journal_today(format_epoch_day(today).into());
    window.set_journal_selected(format_epoch_day(active_note_day).into());
    let week = journal_days(active_note_day, today)
        .map(|day| {
            let mood = state
                .extra
                .options
                .drafts
                .get(&day)
                .or_else(|| state.daily_notes.get(&day))
                .map_or(0, |entry| entry.0);
            JournalDay {
                date: format_epoch_day(day).into(),
                letter: day_initial(day).into(),
                number: format_epoch_day_parts(day).2.to_string().into(),
                mood,
            }
        })
        .collect::<Vec<_>>();
    window.set_journal_week(ModelRc::new(VecModel::from(week)));

    let query = window.get_note_query().trim().to_lowercase();
    let start = days_from_civil(year, month, 1);
    let end = start + days_in_month(year, month) as i64;
    window.set_journal_count(state.daily_notes.range(start..end).count() as i32);
    let mut note_history: Vec<NoteHistoryItem> = state
        .daily_notes
        .iter()
        .rev()
        .filter(|(day, (m, text))| {
            (query.is_empty()
                || text.to_lowercase().contains(&query)
                || mood_name(*m).to_lowercase().contains(&query)
                || format_epoch_day(**day).contains(&query))
                && (!window.get_pinned_only() || state.extra.options.pins.contains(*day))
        })
        .map(|(&day, (m, text))| NoteHistoryItem {
            pinned: state.extra.options.pins.contains(&day),
            day_str: SharedString::from(format_epoch_day(day)),
            date_label: format_short_date(day).into(),
            mood: *m,
            mood_label: SharedString::from(if *m > 0 { mood_name(*m) } else { "Note" }),
            note: SharedString::from(text.as_str()),
            is_selected: day == active_note_day,
        })
        .collect();
    note_history.sort_by_key(|i| !i.pinned);
    window.set_note_history(ModelRc::new(VecModel::from(note_history)));
}
fn greeting(minutes: i32) -> &'static str {
    match minutes {
        0..=719 => "Good morning",
        720..=1019 => "Good afternoon",
        _ => "Good evening",
    }
}

/// The detail calendar shares the Stats rules for weekly and monthly quotas.
fn habit_info_days(habit: &Habit, today: i64) -> Vec<HabitInfoDay> {
    (today - 29..=today)
        .map(|day| {
            let status = if habit.is_skipped_on(day) {
                2
            } else if habit.is_completed_today(day) {
                3
            } else if !habit.is_due_on(day) {
                0
            } else if day == today {
                4
            } else if stats::habit_day_status(std::slice::from_ref(habit), day, today).1 > 0 {
                1
            } else {
                2
            };
            HabitInfoDay {
                day_num: format_epoch_day_parts(day).2.to_string().into(),
                status,
                is_today: day == today,
            }
        })
        .collect()
}

fn sync_ui(window: &MainWindow, state: &mut AppState) {
    sync_options(window, state);
    window.set_save_error(state.unsaved || state.blocked);
    if state.last_deleted.is_empty() {
        window.set_show_undo(false);
    }
    roll_day_if_needed(state);
    for h in &mut state.habits {
        h.sunday = state.extra.week_start_sun;
    }
    let today = today_epoch_day();
    let sel_day = state.selected_day;
    let (sel_y, sel_m, sel_d) = format_epoch_day_parts(sel_day);
    let sel_month_name = MONTHS
        .get((sel_m.saturating_sub(1)) as usize)
        .copied()
        .unwrap_or("Month");
    let weekday = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ][weekday_mon_index(sel_day)];
    window.set_today_date(
        format!(
            "{weekday} · {sel_d} {}",
            MONTHS_SHORT
                .get(sel_m.saturating_sub(1) as usize)
                .copied()
                .unwrap_or("")
        )
        .to_uppercase()
        .into(),
    );
    window.set_greeting(greeting(local_minutes()).into());
    window.set_user_name(SharedString::from(state.extra.user_name.as_str()));
    window.set_default_tab(state.extra.default_tab);
    window.set_week_start_sun(state.extra.week_start_sun);
    window.set_streak_freeze(state.extra.streak_freeze);
    window.set_quiet_hours_enabled(state.extra.quiet_hours_enabled);
    window.set_quiet_start_label(SharedString::from(format!(
        "{:02}:00",
        state.extra.quiet_start_hour
    )));
    window.set_quiet_end_label(SharedString::from(format!(
        "{:02}:00",
        state.extra.quiet_end_hour
    )));
    window.set_daily_summary_enabled(state.extra.daily_summary_enabled);
    window.set_daily_summary_label(SharedString::from(format_12h_inline(&format!(
        "{:02}:00",
        state.extra.daily_summary_hour
    ))));
    window.set_last_backup_label(SharedString::from(state.last_backup_label.as_str()));
    window.set_selected_date_sub(SharedString::from(format!("{sel_month_name} {sel_y}")));
    window.set_manual_dark(state.dark_mode);
    window.set_active_filter(state.active_filter);
    window.set_category_filter(state.category_filter);
    window.set_graph_days(state.graph_days);
    window.set_now_time_label(SharedString::from(local_time_label()));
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
    let week_days: Vec<WeekDayItem> = (0..total_days)
        .map(|i| {
            let day = strip_start + i;
            let (_, _, dom) = format_epoch_day_parts(day);
            let (done_cnt, total_habits) = daily(&state.habits, day);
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

    stats::refresh(window, state, today, sel_day);
    sync_timeline(window, state);
    let (note_mood, note_text) = state
        .daily_notes
        .get(&sel_day)
        .cloned()
        .unwrap_or((0, String::new()));
    window.set_daily_mood(note_mood);
    window.set_daily_note(SharedString::from(note_text));

    if window.get_show_note_modal() {
        sync_reflections(window, state);
    }

    // Sync Settings toggles
    window.set_haptics_enabled(state.haptics_enabled);
    window.set_reminders_enabled(state.reminders_enabled);
    window.set_water_id(state.habits.iter().find(|h| h.water).map_or(0, |h| h.id));
    window.set_water_reminders_enabled(state.water_reminders_enabled);
    window.set_group_by_slot(state.group_by_slot);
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
    if let Some(tz_offset) = get_android_utc_offset_secs(Some(&app_handle)) {
        LOCAL_TZ_OFFSET_SECS.store(tz_offset, Ordering::Relaxed);
    }
    let today = today_epoch_day();
    let startup_lock = writer();
    let (snapshot, blocked) = startup_snapshot(save_path.as_deref(), today);
    set_pending_save(blocked);
    let (
        initial_habits,
        dark_mode,
        daily_notes,
        (
            haptics_enabled,
            reminders_enabled,
            water_reminders_enabled,
            _,
            _,
            onboarding_done,
            group_by_slot,
        ),
        extra,
    ) = snapshot;
    let mut extra = extra;
    if !save_path.as_ref().is_some_and(|p| p.exists()) {
        extra.week_start_sun = get_android_week_start_sun(Some(&app_handle));
    }
    window.set_show_stats(extra.default_tab == 1);
    let last_backup_label = get_android_last_backup(Some(&app_handle));

    let next_id = extra
        .high_water
        .max(initial_habits.iter().map(|h| h.id).max().unwrap_or(0))
        + 1;
    let (cal_year, cal_month, _) = format_epoch_day_parts(today);

    let state = Rc::new(RefCell::new(AppState {
        habits: initial_habits,
        next_id,
        active_filter: 0,
        category_filter: -1,
        search_query: String::new(),
        streak_cache: BTreeMap::new(),
        dark_mode,
        group_by_slot,
        graph_days: 7,
        selected_day: today,
        last_today: today,
        selected_cal_day: today,
        note_edit_day: 0,
        cal_year,
        cal_month,
        last_deleted: Vec::new(),
        stats_dirty: true,
        daily_notes,
        haptics_enabled,
        reminders_enabled,
        water_reminders_enabled,

        onboarding_done,
        extra,
        note_undo: None,
        range: None,
        last_backup_label,
        blocked,
        unsaved: false,
        revision: version(),
        restore: imported(),
        new_days_mask: 0x7f,
        edit_days_mask: 0x7f,
        save_path,
        toast_timer: None,
        milestone_timer: None,
        checkin_undo: None,
        checkin_undo_timer: None,
        input_error_timer: None,
        android_app: Some(app_handle),
    }));

    {
        let mut st = state.borrow_mut();
        if st.blocked {
            call_void_method(st.android_app.as_ref(), "readFailed")
        } else {
            if !st.save_path.as_ref().is_some_and(|p| p.exists()) {
                save_and_stamp(&mut st);
            }
            if st.onboarding_done {
                reconcile(&st, &st.habits);
            }
        }
    }
    drop(startup_lock);
    extras::connect(&window, &state);
    habit_tools::connect(&window, &state);
    sync_ui(&window, &mut state.borrow_mut());
    {
        let state = state.clone();
        window.on_backup_options(move || {
            call_void_method(state.borrow().android_app.as_ref(), "autoBackupOptions")
        });
    }
    {
        let state = state.clone();
        let weak = window.as_weak();
        window.on_retry_save(move || {
            let mut st = state.borrow_mut();
            let _transaction = begin_change(&mut st);
            if save_and_stamp(&mut st) {
                reconcile(&st, &st.habits);
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut st)
            }
        });
    }
    let clock = Timer::default();
    {
        let state = state.clone();
        let weak = window.as_weak();
        let mut minute = local_minutes();
        clock.start(TimerMode::Repeated, Duration::from_secs(2), move || {
            let Some(w) = weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            if pending_error() && !st.unsaved && !st.blocked {
                st.unsaved = true;
                w.set_save_error(true);
                call_void_method(st.android_app.as_ref(), "saveFailed");
            }
            if consume_exact_alarm_prompt(st.android_app.as_ref()) {
                w.set_show_exact_alarm_modal(true);
            }
            let restore_count = consume_restore_prompt(st.android_app.as_ref());
            if restore_count >= 0 {
                w.set_restore_habit_count(restore_count);
                w.set_show_restore_modal(true);
            }
            let lock_mode = consume_lock_prompt(st.android_app.as_ref());
            if lock_mode >= 0 {
                w.set_lock_modal_enable(lock_mode == 1);
                w.set_show_lock_modal(true);
            }
            let vib_ms = consume_vibration_prompt(st.android_app.as_ref());
            if vib_ms >= 0 {
                w.set_vibration_ms(vib_ms);
                w.set_show_vibration_modal(true);
            }
            let tick = local_minutes();
            if tick == minute
                && st.last_today == today_epoch_day()
                && st.revision == version()
                && w.get_settings_page() != 4
            {
                return;
            }
            let offset_opt = get_android_utc_offset_secs(st.android_app.as_ref());
            let changed = offset_opt.is_some_and(|offset| {
                LOCAL_TZ_OFFSET_SECS.swap(offset, Ordering::Relaxed) != offset
            });
            let now = local_minutes();
            if w.get_settings_page() == 4 {
                let label = get_android_last_backup(st.android_app.as_ref());
                if label != st.last_backup_label {
                    w.set_last_backup_label(label.as_str().into());
                    st.last_backup_label = label;
                }
            }
            // Avoid replacing note history, calendar and statistics models while the user is typing.
            if !changed && st.last_today == today_epoch_day() && st.revision == version() {
                if now != minute {
                    minute = now;
                    w.set_now_time_label(local_time_label().into());
                    w.set_greeting(greeting(local_minutes()).into());
                }
                return;
            }
            let prev_restore = st.restore;
            let _lock = begin_change(&mut st);
            let restored = prev_restore != st.restore;
            if changed {
                call_void_method(st.android_app.as_ref(), "refreshAlarms")
            }
            if restored {
                st.checkin_undo = None;
                st.checkin_undo_timer = None;
                w.set_show_undo(false);
                w.set_show_checkin_undo(false);
                w.set_show_edit(false);
                w.set_show_note_modal(false);
                w.set_show_habit_info(false);
                w.set_show_restore_modal(false);
                w.set_show_lock_modal(false);
                w.set_show_vibration_modal(false);
                w.set_show_exact_alarm_modal(false);
                w.set_show_restore_defaults_modal(false);
                w.set_habit_tool(0);
                w.set_show_water_serving(false);
                w.set_range_message("".into());
            }
            minute = now;
            sync_ui(&w, &mut st);
        });
    }

    // Welcome screen / Splash initialization
    window.set_is_first_launch(!onboarding_done);
    window.set_show_welcome(!onboarding_done);
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_finish_onboarding(move || {
            let Some(w) = weak.upgrade() else { return };
            let ok = {
                let mut st = state.borrow_mut();
                let _transaction = begin_change(&mut st);
                st.onboarding_done = true;
                let app_ref = st.android_app.clone();
                let saved = save_and_stamp(&mut st);
                reconcile(&st, &st.habits);
                call_void_method(app_ref.as_ref(), "requestNotificationPermissionDelayed");
                saved
            };
            w.set_save_error(!ok);
            w.set_is_first_launch(false);
            w.set_show_welcome(false);
        });
    }

    // Settings toggles
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_haptics(move || {
            {
                let mut st = state.borrow_mut();
                let _transaction = begin_change(&mut st);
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
                let _transaction = begin_change(&mut st);
                st.reminders_enabled = !st.reminders_enabled;
                let en = st.reminders_enabled;
                let app_ref = st.android_app.clone();
                if save_and_stamp(&mut st) {
                    set_android_reminder_flag(app_ref.as_ref(), "setRemindersEnabled", en);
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
        window.on_toggle_water_reminders(move || {
            {
                let mut st = state.borrow_mut();
                let _transaction = begin_change(&mut st);
                st.water_reminders_enabled = !st.water_reminders_enabled;
                let en = st.water_reminders_enabled;
                let app_ref = st.android_app.clone();
                if save_and_stamp(&mut st) {
                    set_android_reminder_flag(app_ref.as_ref(), "setWaterRemindersEnabled", en);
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
        window.on_reset_today(move || {
            {
                let mut st = state.borrow_mut();
                let _transaction = begin_change(&mut st);
                let t = today_epoch_day();
                for h in st.habits.iter_mut() {
                    h.progress.remove(&t);
                    h.skipped.remove(&t);
                }
                st.checkin_undo = None;
                st.checkin_undo_timer = None;
                st.stats_dirty = true;
                save_and_stamp(&mut st);
                if st.haptics_enabled {
                    trigger_haptic(st.android_app.as_ref());
                }
            }
            if let Some(w) = weak.upgrade() {
                w.set_show_checkin_undo(false);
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
                let _transaction = begin_change(&mut st);
                st.habits.clear();
                st.daily_notes.clear();
                st.extra.options.weekly_reviews.clear();
                st.note_undo = None;
                st.checkin_undo = None;
                st.checkin_undo_timer = None;
                st.extra.options.drafts.clear();
                st.extra.options.pins.clear();
                st.selected_cal_day = 0;
                st.note_edit_day = 0;
                st.range = None;
                st.graph_days = 7;
                st.last_deleted.clear();
                st.toast_timer = None;
                st.stats_dirty = true;
                if save_and_stamp(&mut st) {
                    if let Some(path) = st.save_path.as_deref() {
                        let _ = fs::remove_file(path.with_extension("previous"));
                    }
                    reconcile(&st, &st.habits);
                }
            }
            if let Some(w) = weak.upgrade() {
                w.set_show_undo(false);
                w.set_range_message("".into());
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
                w.set_nav_hidden(false);
                sync_timeline(&w, &mut state.borrow_mut());
            }
        });
    }

    // Share formatted Stats report via Android Share Sheet
    {
        let state = Rc::clone(&state);
        window.on_share_stats(move || {
            let mut st = state.borrow_mut();
            let _transaction = begin_change(&mut st);
            let (start, end) = stats::report_range(&st, today_epoch_day());
            let report = range_report(&st.habits, start, end);
            share_stats_text(st.android_app.as_ref(), &report);
        });
    }

    // Settings: Share TSV via Android Share Sheet
    {
        let state = Rc::clone(&state);
        window.on_share_backup(move || {
            let mut st = state.borrow_mut();
            let _transaction = begin_change(&mut st);
            if !save_and_stamp(&mut st) {
                return;
            }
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
                let _transaction = begin_change(&mut st);
                for h in st.habits.iter_mut() {
                    let mode = h.status_on(today_epoch_day());
                    h.details.status.clear();
                    h.details.status.insert(today_epoch_day(), mode);
                    h.target = h.at(today_epoch_day()).target;
                    h.created = today_epoch_day();
                    h.details.planned_targets.retain(|day, _| *day > h.created);
                    h.rules.clear();
                    h.progress.clear();
                    h.skipped.clear();
                }
                st.last_deleted.clear();
                st.daily_notes.clear();
                st.extra.options.weekly_reviews.clear();
                st.note_undo = None;
                st.extra.options.drafts.clear();
                st.extra.options.pins.clear();
                st.selected_cal_day = 0;
                st.note_edit_day = 0;
                st.range = None;
                st.graph_days = 7;
                st.stats_dirty = true;
                if save_and_stamp(&mut st) {
                    if let Some(path) = st.save_path.as_deref() {
                        let _ = fs::remove_file(path.with_extension("previous"));
                    }
                }
                if st.haptics_enabled {
                    trigger_haptic(st.android_app.as_ref());
                }
            }
            if let Some(w) = weak.upgrade() {
                w.set_range_message("".into());
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Settings: Export / Import TSV backup via Android Storage Access Framework
    {
        let state = Rc::clone(&state);
        window.on_export_backup(move || {
            let mut st = state.borrow_mut();
            let _transaction = begin_change(&mut st);
            if !save_and_stamp(&mut st) {
                return;
            }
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
    {
        let state = Rc::clone(&state);
        window.on_confirm_restore_backup(move || {
            let st = state.borrow();
            call_void_method(st.android_app.as_ref(), "confirmRestoreBackup");
        });
    }
    {
        let state = Rc::clone(&state);
        window.on_cancel_restore_backup(move || {
            let st = state.borrow();
            call_void_method(st.android_app.as_ref(), "cancelRestoreBackup");
        });
    }
    {
        let state = Rc::clone(&state);
        window.on_set_app_lock(move |enable| {
            let st = state.borrow();
            set_app_lock(st.android_app.as_ref(), enable);
        });
    }
    {
        let state = Rc::clone(&state);
        window.on_set_vibration_duration(move |ms| {
            let st = state.borrow();
            set_vibration_duration(st.android_app.as_ref(), ms);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_undo_checkin(move || {
            let Some(w) = weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            let _tx = begin_change(&mut st);
            if let Some((id, day, prev_prog, was_skipped)) = st.checkin_undo.take() {
                if let Some(h) = st.habits.iter_mut().find(|h| h.id == id) {
                    if let Some(p) = prev_prog {
                        h.progress.insert(day, p);
                    } else {
                        h.progress.remove(&day);
                    }
                    if was_skipped {
                        h.skipped.insert(day);
                    } else {
                        h.skipped.remove(&day);
                    }
                    st.stats_dirty = true;
                    st.streak_cache.remove(&id);
                    if queue_save(&mut st) {
                        call_void_method(st.android_app.as_ref(), "refreshWidget");
                    }
                }
            }
            st.checkin_undo_timer = None;
            w.set_show_checkin_undo(false);
            sync_ui(&w, &mut st);
        });
    }

    // Refresh Stats models lazily whenever user switches to the Stats tab
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_stats_opened(move || {
            {
                let mut st = state.borrow_mut();
                let _transaction = begin_change(&mut st);
                let today = today_epoch_day();
                let (y, m, _) = format_epoch_day_parts(today);
                if st.selected_cal_day == 0 && st.cal_year == y && st.cal_month == m {
                    st.selected_cal_day = today;
                }
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Toggle dark / light monochrome theme

    // Set Stats range: 7, 14, 30, or 0 (All)
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_set_graph_days(move |days| {
            {
                let mut st = state.borrow_mut();
                let _transaction = begin_change(&mut st);
                st.range = None;
                st.graph_days = match days {
                    14 | 30 | 0 => days,
                    _ => 7,
                };
                st.stats_dirty = true;
            }
            if let Some(w) = weak.upgrade() {
                w.set_range_message("".into());
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    // Calendar day tap -> show that day's habits and completion inside Stats
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_select_calendar_date(move |date_str| {
            let Some(target) = parse_epoch_day(&date_str) else {
                return;
            };
            let mut st = state.borrow_mut();
            let _transaction = begin_change(&mut st);
            let today = today_epoch_day();
            if target <= today {
                st.selected_cal_day = target;
                if let Some(w) = weak.upgrade() {
                    stats::refresh_selected_day(&w, &st, today);
                }
            } else {
                st.selected_cal_day = 0;
                if let Some(w) = weak.upgrade() {
                    stats::refresh_selected_day(&w, &st, today);
                    w.set_selected_day_label(SharedString::from(format!(
                        "{date_str}  ·  Upcoming"
                    )));
                }
            }
        });
    }

    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_open_calendar_date(move |date| {
            let Some(day) = parse_epoch_day(&date) else {
                return;
            };
            let Some(w) = weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            let _transaction = begin_change(&mut st);
            if day > today_epoch_day() {
                return;
            }
            st.selected_day = day;
            w.set_show_stats(false);
            w.set_nav_hidden(false);
            sync_ui(&w, &mut st);
            w.set_week_scroll_seq(w.get_week_scroll_seq() + 1);
        });
    }

    // Calendar month navigation
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_prev_month(move || {
            let mut st = state.borrow_mut();
            let _transaction = begin_change(&mut st);
            if st.cal_month == 1 {
                st.cal_month = 12;
                st.cal_year -= 1;
            } else {
                st.cal_month -= 1;
            }
            let today = today_epoch_day();
            let (y, m, _) = format_epoch_day_parts(today);
            st.selected_cal_day = if st.cal_year == y && st.cal_month == m {
                today
            } else {
                0
            };
            if let Some(w) = weak.upgrade() {
                stats::refresh_calendar(&w, &st, today);
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_next_month(move || {
            let mut st = state.borrow_mut();
            let _transaction = begin_change(&mut st);
            if st.cal_month == 12 {
                st.cal_month = 1;
                st.cal_year += 1;
            } else {
                st.cal_month += 1;
            }
            let today = today_epoch_day();
            let (y, m, _) = format_epoch_day_parts(today);
            st.selected_cal_day = if st.cal_year == y && st.cal_month == m {
                today
            } else {
                0
            };
            if let Some(w) = weak.upgrade() {
                stats::refresh_calendar(&w, &st, today);
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_jump_to_today_month(move || {
            let mut st = state.borrow_mut();
            let _transaction = begin_change(&mut st);
            let today = today_epoch_day();
            let (y, m, _) = format_epoch_day_parts(today);
            st.cal_year = y;
            st.cal_month = m;
            st.selected_cal_day = today;
            if let Some(w) = weak.upgrade() {
                stats::refresh_calendar(&w, &st, today);
            }
        });
    }

    // Add habit (with custom time, target tap count, category & frequency)
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_add_habit(move |raw_text, raw_time, category, freq| {
            let title = raw_text.trim().to_string();
            let title_lower = title.to_ascii_lowercase();
            if title.is_empty() {
                if let Some(w) = weak.upgrade() {
                    w.set_input_error_msg(SharedString::from("Enter a habit name"));
                    w.set_input_error(true);
                    let weak_timer = w.as_weak();
                    let timer = Timer::default();
                    timer.start(
                        TimerMode::SingleShot,
                        Duration::from_millis(2200),
                        move || {
                            if let Some(win) = weak_timer.upgrade() {
                                win.set_input_error(false);
                                win.set_input_error_msg(SharedString::from(""));
                            }
                        },
                    );
                    state.borrow_mut().input_error_timer = Some(timer);
                }
                return;
            }
            let custom_time = sanitize_custom_time(&raw_time);
            let Some(form) = weak.upgrade() else { return };
            let Some(details) = read_fields(&form, &custom_time) else {
                return;
            };
            let Some(clean_target) = read_goal_count(&form) else {
                return;
            };
            let clean_cat = category.clamp(0, (CATEGORIES.len() - 1) as i32);
            let clean_freq = freq.clamp(0, (FREQS.len() - 1) as i32);
            let mut is_dup = false;
            {
                let mut st = state.borrow_mut();
                let _transaction = begin_change(&mut st);
                if st
                    .habits
                    .iter()
                    .any(|h| h.title.trim().to_ascii_lowercase() == title_lower)
                {
                    is_dup = true;
                } else {
                    let id = st.next_id;
                    st.next_id += 1;
                    let form_mask = form.get_new_days_mask().clamp(0, 127) as u8;
                    let days_mask = if clean_freq >= 4 {
                        form.get_period_count()
                            .clamp(if clean_freq == 4 { 2 } else { 1 }, 31)
                            as u8
                    } else if clean_freq == 3 {
                        form_mask.max(1)
                    } else {
                        0x7f
                    };
                    st.new_days_mask = 0x7f;
                    st.habits.push(Habit {
                        id,
                        created: today_epoch_day(),
                        water: false,
                        rules: BTreeMap::new(),
                        details,
                        sunday: false,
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
                    if save_and_stamp(&mut st) {
                        reconcile(&st, &st.habits);
                    }
                    if st.haptics_enabled {
                        trigger_haptic(st.android_app.as_ref());
                    }
                }
            }
            if is_dup {
                form.set_input_error_msg(SharedString::from("Habit already exists"));
                form.set_input_error(true);
                let weak_timer = form.as_weak();
                let timer = Timer::default();
                timer.start(
                    TimerMode::SingleShot,
                    Duration::from_millis(2200),
                    move || {
                        if let Some(win) = weak_timer.upgrade() {
                            win.set_input_error(false);
                            win.set_input_error_msg(SharedString::from(""));
                        }
                    },
                );
                state.borrow_mut().input_error_timer = Some(timer);
                return;
            }
            form.set_new_habit_text(SharedString::from(""));
            form.set_new_habit_time(SharedString::from(""));
            form.set_new_habit_time_display(SharedString::from("Any time"));
            form.set_goal_count("1".into());
            form.set_new_habit_category(0);
            form.set_new_habit_freq(0);
            form.set_new_days_mask(0x7f);
            form.set_input_error(false);
            form.set_input_error_msg(SharedString::from(""));
            form.set_show_add(false);
            sync_ui(&form, &mut state.borrow_mut());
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
                let prev_restore = st.restore;
                let _transaction = begin_change(&mut st);
                if st.restore != prev_restore {
                    if let Some(w) = weak.upgrade() {
                        sync_ui(&w, &mut st);
                    }
                    return;
                }
                let sel_day = st.selected_day;
                let today = today_epoch_day();
                if sel_day > today {
                    return;
                }
                if let Some(h) = st.habits.iter_mut().find(|h| h.id == id) {
                    if h.status_on(today) != 0 || h.status_on(sel_day) != 0 {
                        return;
                    }
                    if h.skipped.contains(&sel_day) {
                        h.skipped.remove(&sel_day);
                        now_skipped = false;
                    } else {
                        if sel_day < h.created {
                            if let Some((_, &first_rule)) = h.rules.first_key_value() {
                                h.rules.entry(sel_day).or_insert(first_rule);
                            }
                            h.created = sel_day;
                        }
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

    // Save Daily Note / Mood log for the currently selected day
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_open_note_sheet(move || {
            let (m, text) = {
                let mut st = state.borrow_mut();
                let _transaction = begin_change(&mut st);
                let target = st.selected_day;
                st.note_edit_day = target;
                st.extra
                    .options
                    .drafts
                    .get(&target)
                    .or_else(|| st.daily_notes.get(&target))
                    .cloned()
                    .unwrap_or((0, String::new()))
            };
            if let Some(w) = weak.upgrade() {
                let has_entry = m > 0 || !text.trim().is_empty();
                w.set_edit_mood(m);
                w.set_edit_note_text(SharedString::from(text));
                w.set_note_composer_open(
                    !has_entry || {
                        let st = state.borrow();
                        st.extra.options.drafts.contains_key(&st.note_edit_day)
                    },
                );
                sync_reflections(&w, &state.borrow());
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
                let _transaction = begin_change(&mut st);
                st.note_edit_day = target;
                st.extra
                    .options
                    .drafts
                    .get(&target)
                    .or_else(|| st.daily_notes.get(&target))
                    .cloned()
                    .unwrap_or((0, String::new()))
            };
            if let Some(w) = weak.upgrade() {
                w.set_edit_mood(m);
                w.set_edit_note_text(SharedString::from(text));
                w.set_note_composer_open(true);
                sync_reflections(&w, &state.borrow());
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
                let _transaction = begin_change(&mut st);
                if let Some(old) = st.daily_notes.remove(&target) {
                    let pinned = st.extra.options.pins.remove(&target);
                    st.note_undo = Some((target, old, pinned));
                }
                st.extra.options.drafts.remove(&target);
                st.stats_dirty = true;
                save_and_stamp(&mut st);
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
                let _transaction = begin_change(&mut st);
                let target_day = if st.note_edit_day != 0 {
                    st.note_edit_day
                } else {
                    st.selected_day
                };
                st.extra.options.drafts.remove(&target_day);
                if st
                    .note_undo
                    .as_ref()
                    .is_some_and(|(d, _, _)| *d == target_day)
                {
                    st.note_undo = None;
                }
                let clean = raw_note.trim().to_string();
                let m = mood.clamp(0, 4);
                if m == 0 && clean.is_empty() {
                    st.daily_notes.remove(&target_day);
                } else {
                    st.daily_notes.insert(target_day, (m, clean));
                }
                st.stats_dirty = true;
                save_and_stamp(&mut st);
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
            let mut st = state.borrow_mut();
            let _transaction = begin_change(&mut st);
            let today = today_epoch_day();
            st.selected_day = (today + day_offset as i64).min(today);
            if let Some(w) = weak.upgrade() {
                w.set_nav_hidden(false);
                sync_ui(&w, &mut st);
            }
        });
    }

    // Increment multi-step tap count (e.g. 0->1->2->3->4->0) or toggle 0<->1 for normal habits
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_toggle_habit(move |id, amount| {
            let mut celebration: Option<String> = None;
            let mut undo_msg: Option<String> = None;
            {
                let mut st = state.borrow_mut();
                let prev_restore = st.restore;
                let _transaction = begin_change(&mut st);
                if st.restore != prev_restore {
                    if let Some(w) = weak.upgrade() {
                        sync_ui(&w, &mut st);
                    }
                    return;
                }
                let target_day = st.selected_day;
                let today = today_epoch_day();
                if target_day > today {
                    return;
                }
                let app_ref = st.android_app.clone();
                let freeze = st.extra.streak_freeze;
                let mut completed_now_title: Option<(String, i32)> = None;
                let mut undo_entry: Option<(i32, i64, Option<i32>, bool)> = None;
                let due_count_before = st.habits.iter().filter(|h| h.is_due_on(target_day)).count();
                let was_all_done = due_count_before > 0
                    && st
                        .habits
                        .iter()
                        .filter(|h| h.is_due_on(target_day))
                        .all(|h| h.is_completed_today(target_day));
                if let Some(h) = st.habits.iter_mut().find(|h| h.id == id) {
                    if h.status_on(today) != 0 || h.status_on(target_day) != 0 {
                        return;
                    }
                    let cur = h.count_on(target_day);
                    let goal = h.at(target_day).target;
                    if h.water && ((amount != -1 && cur >= goal) || (amount == -1 && cur == 0)) {
                        return;
                    }
                    let prev_prog = h.progress.get(&target_day).copied();
                    let was_skipped = h.skipped.contains(&target_day);
                    undo_entry = Some((id, target_day, prev_prog, was_skipped));
                    if target_day < h.created {
                        if let Some((_, &first_rule)) = h.rules.first_key_value() {
                            h.rules.entry(target_day).or_insert(first_rule);
                        }
                        h.created = target_day;
                    }
                    h.skipped.remove(&target_day);
                    if (h.water && amount == -1) || (!h.water && cur >= goal) {
                        h.progress.remove(&target_day);
                        undo_msg = Some(format!("Cleared \"{}\"", h.title));
                    } else {
                        let next_c = if h.water {
                            let serving = if matches!(amount, 250 | 500 | 750 | 1000) {
                                amount
                            } else {
                                h.details.serving_ml.unwrap_or(250)
                            };
                            (cur + serving).min(goal)
                        } else {
                            cur + 1
                        };
                        h.progress.insert(target_day, next_c);
                        if next_c >= goal {
                            undo_msg = Some(format!("Marked \"{}\" done", h.title));
                        } else {
                            undo_msg = Some(format!("Updated \"{}\"", h.title));
                        }
                        if cur < goal && next_c >= goal {
                            let s = h.current_streak_with_freeze(today, freeze);
                            completed_now_title = Some((h.title.clone(), s));
                        }
                    }
                    st.stats_dirty = true;
                    st.streak_cache.remove(&id);
                    if queue_save(&mut st) {
                        call_void_method(st.android_app.as_ref(), "refreshWidget");
                    }
                    if st.haptics_enabled {
                        trigger_haptic(app_ref.as_ref());
                    }
                }
                st.checkin_undo = undo_entry;
                let due_count_after = st.habits.iter().filter(|h| h.is_due_on(target_day)).count();
                let is_all_done = due_count_after > 0
                    && st
                        .habits
                        .iter()
                        .filter(|h| h.is_due_on(target_day))
                        .all(|h| h.is_completed_today(target_day));
                if target_day == today && is_all_done && !was_all_done {
                    celebration =
                        Some(format!("All {due_count_after} due habits completed today!"));
                } else if let Some((title, streak)) = completed_now_title {
                    if matches!(streak, 7 | 14 | 30 | 60 | 100 | 365) {
                        celebration = Some(format!("{streak}-day streak on {title}!"));
                    }
                }
            }
            if let Some(w) = weak.upgrade() {
                if let Some(msg) = undo_msg {
                    w.set_checkin_undo_label(SharedString::from(msg));
                    w.set_show_checkin_undo(true);
                    let weak_u = w.as_weak();
                    let timer = Timer::default();
                    timer.start(
                        TimerMode::SingleShot,
                        Duration::from_millis(3500),
                        move || {
                            if let Some(win) = weak_u.upgrade() {
                                win.set_show_checkin_undo(false);
                            }
                        },
                    );
                    state.borrow_mut().checkin_undo_timer = Some(timer);
                }
                if let Some(msg) = celebration {
                    w.set_milestone_label(SharedString::from(msg));
                    w.set_show_milestone(true);
                    let weak_m = w.as_weak();
                    let timer = Timer::default();
                    timer.start(
                        TimerMode::SingleShot,
                        Duration::from_millis(3200),
                        move || {
                            if let Some(win) = weak_m.upgrade() {
                                win.set_show_milestone(false);
                            }
                        },
                    );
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
                let prev_restore = st.restore;
                let _transaction = begin_change(&mut st);
                if st.restore != prev_restore {
                    if let Some(w) = weak.upgrade() {
                        sync_ui(&w, &mut st);
                    }
                    return;
                }
                if let Some(idx) = st.habits.iter().position(|h| h.id == id) {
                    let removed = st.habits.remove(idx);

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
                    if save_and_stamp(&mut st) {
                        reconcile(&st, &st.habits);
                    }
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
                let _transaction = begin_change(&mut st);
                if let Some((idx, habit)) = st.last_deleted.pop() {
                    if !st.habits.iter().any(|h| h.id == habit.id) {
                        let insert_at = idx.min(st.habits.len());
                        st.habits.insert(insert_at, habit);
                        if st.haptics_enabled {
                            trigger_haptic(st.android_app.as_ref());
                        }
                        st.stats_dirty = true;
                        if save_and_stamp(&mut st) {
                            reconcile(&st, &st.habits);
                        }
                    }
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
                } else {
                    w.set_show_undo(false);
                }
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_select_water_serving(move |id, ml| {
            if !matches!(ml, 250 | 500 | 750 | 1000) {
                return;
            }
            let mut st = state.borrow_mut();
            let _transaction = begin_change(&mut st);
            if let Some(habit) = st.habits.iter_mut().find(|h| h.id == id && h.water) {
                habit.details.serving_ml = (ml != 250).then_some(ml);
                save_and_stamp(&mut st);
                if let Some(w) = weak.upgrade() {
                    sync_ui(&w, &mut st);
                }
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

                let days_vec = habit_info_days(&h, today);

                let cur_streak = h.current_streak_with_freeze(today, freeze);
                let best_streak = h.streaks(h.created, today, freeze).1;
                let rate_30 = h.rate(today - 29, today);

                w.set_info_description(h.details.description.as_str().into());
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
                w.set_edit_water(h.water);
                let plan = &h.details.plan;
                w.set_water_times(plan.fixed.replace(",", ", ").into());
                w.set_water_interval(plan.interval);
                w.set_wake_time(plan.wake.as_str().into());
                w.set_sleep_time(plan.sleep.as_str().into());
                w.set_water_goal(h.at(today).target.to_string().into());
                w.set_edit_status(h.status_on(today));
                w.set_goal_unit(h.details.unit.as_str().into());
                w.set_habit_description(h.details.description.as_str().into());
                w.set_more_times(h.details.reminders.join(", ").into());
                w.set_field_error("".into());
                w.set_period_count(if h.freq >= 4 { h.days_mask as i32 } else { 2 });
                w.set_edit_id(h.id);
                w.set_edit_title(SharedString::from(h.title.as_str()));
                w.set_edit_category(h.category);
                w.set_edit_slot(h.slot);
                w.set_edit_time(SharedString::from(h.custom_time.as_str()));
                w.set_edit_time_display(SharedString::from(format_12h_inline(&h.custom_time)));
                w.set_edit_freq(h.freq);
                let mask = if h.freq == 3 { h.days_mask } else { 127 };
                w.set_edit_days_mask(mask as i32);
                state.borrow_mut().edit_days_mask = mask;
                w.set_edit_target(h.at(today).target.max(1));
                w.set_goal_count(h.at(today).target.to_string().into());
                w.set_edit_icon(h.custom_icon);
                let sel_day = state.borrow().selected_day;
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
        window.on_save_edit(
            move |id, raw_title, category, _slot, raw_time, freq, target, custom_icon| {
                let title = raw_title.trim().to_string();
                let title_lower = title.to_ascii_lowercase();
                if title.is_empty() {
                    if let Some(w) = weak.upgrade() {
                        w.set_edit_error_msg(SharedString::from("Enter a habit name"));
                        w.set_edit_error(true);
                        let weak_timer = w.as_weak();
                        let timer = Timer::default();
                        timer.start(
                            TimerMode::SingleShot,
                            Duration::from_millis(2200),
                            move || {
                                if let Some(win) = weak_timer.upgrade() {
                                    win.set_edit_error(false);
                                    win.set_edit_error_msg(SharedString::from(""));
                                }
                            },
                        );
                        state.borrow_mut().input_error_timer = Some(timer);
                    }
                    return;
                }
                let custom_time = sanitize_custom_time(&raw_time);
                let Some(form) = weak.upgrade() else { return };
                let Some(mut details) = read_fields(
                    &form,
                    if form.get_edit_water() {
                        ""
                    } else {
                        &custom_time
                    },
                ) else {
                    return;
                };
                let mut target = target;
                let mut custom_time = custom_time;
                if form.get_edit_water() {
                    let Some(ml) = form
                        .get_water_goal()
                        .trim()
                        .parse::<i32>()
                        .ok()
                        .filter(|n| (1..=10_000_000).contains(n) || *n == target)
                    else {
                        form.set_field_error("Enter a goal from 1 to 10000000 ml.".into());
                        return;
                    };
                    let Some(plan) = WaterPlan::parse(
                        &form.get_water_times(),
                        form.get_water_interval(),
                        &form.get_wake_time(),
                        &form.get_sleep_time(),
                    ) else {
                        form.set_field_error(
                            "Use four different times and separate wake and sleep times (HH:MM)."
                                .into(),
                        );
                        return;
                    };
                    custom_time = if plan.interval == 0 {
                        plan.fixed
                            .split(',')
                            .next()
                            .unwrap_or(&plan.fixed)
                            .to_string()
                    } else {
                        plan.wake.clone()
                    };
                    details.plan = plan;
                    details.unit = "ml".into();
                    target = ml;
                } else {
                    let Some(count) = read_goal_count(&form) else {
                        return;
                    };
                    target = count;
                }
                let mut restored = false;
                let mut is_dup = false;
                let mut water_mismatch = false;
                {
                    let mut st = state.borrow_mut();
                    let prev_restore = st.restore;
                    let _transaction = begin_change(&mut st);
                    if st.restore != prev_restore {
                        restored = true;
                    } else if st
                        .habits
                        .iter()
                        .any(|h| h.id != id && h.title.trim().to_ascii_lowercase() == title_lower)
                    {
                        is_dup = true;
                    } else {
                        let edit_mask = form.get_edit_days_mask().clamp(0, 127) as u8;
                        if let Some(h) = st.habits.iter_mut().find(|h| h.id == id) {
                            if h.water != form.get_edit_water() {
                                water_mismatch = true;
                            } else {
                                h.title = if h.water
                                    && (title == "Drink 4L Water"
                                        || title == format!("Drink Water · {} ml", h.target))
                                    && target != h.target
                                {
                                    format!("Drink Water · {target} ml")
                                } else {
                                    title.clone()
                                };
                                details.status = std::mem::take(&mut h.details.status);
                                details.serving_ml = h.details.serving_ml;
                                details.planned_targets =
                                    std::mem::take(&mut h.details.planned_targets);
                                h.details = details;
                                let old = h.rule();
                                let effective_goal = h.at(today_epoch_day()).target;
                                h.category = category.clamp(0, (CATEGORIES.len() - 1) as i32);
                                h.slot = infer_slot_from_time(&custom_time);
                                h.custom_time = custom_time.clone();
                                h.freq = freq.clamp(0, (FREQS.len() - 1) as i32);
                                h.days_mask = if h.freq >= 4 {
                                    form.get_period_count()
                                        .clamp(if h.freq == 4 { 2 } else { 1 }, 31)
                                        as u8
                                } else if h.freq == 3 {
                                    edit_mask.max(1)
                                } else {
                                    0x7f
                                };
                                h.target = if h.water {
                                    target
                                } else {
                                    target.clamp(1, 9999)
                                };
                                if old != h.rule() || effective_goal != h.target {
                                    h.rules.entry(h.created).or_insert(old);
                                    h.rules.insert(today_epoch_day().max(h.created), h.rule());
                                }
                                h.custom_icon = custom_icon.clamp(-1, 8);
                                let app_ref = st.android_app.clone();
                                st.stats_dirty = true;
                                if save_and_stamp(&mut st) {
                                    reconcile(&st, &st.habits);
                                }
                                if st.haptics_enabled {
                                    trigger_haptic(app_ref.as_ref());
                                }
                            }
                        }
                    }
                }
                if is_dup {
                    form.set_edit_error_msg(SharedString::from("Habit already exists"));
                    form.set_edit_error(true);
                    let weak_timer = form.as_weak();
                    let timer = Timer::default();
                    timer.start(
                        TimerMode::SingleShot,
                        Duration::from_millis(2200),
                        move || {
                            if let Some(win) = weak_timer.upgrade() {
                                win.set_edit_error(false);
                                win.set_edit_error_msg(SharedString::from(""));
                            }
                        },
                    );
                    state.borrow_mut().input_error_timer = Some(timer);
                    return;
                }
                if water_mismatch {
                    form.set_field_error("Habit changed externally. Reopen to edit.".into());
                    return;
                }
                let _ = restored;
                form.set_edit_error(false);
                form.set_edit_error_msg(SharedString::from(""));
                form.set_show_edit(false);
                sync_ui(&form, &mut state.borrow_mut());
            },
        );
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
                    let h24 =
                        format_12h_to_24h(w.get_tp_hour(), w.get_tp_minute(), w.get_tp_is_pm());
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
            let Some(w) = weak.upgrade() else { return };
            let cur = if for_edit == 1 {
                w.get_edit_days_mask().clamp(0, 127) as u8
            } else {
                w.get_new_days_mask().clamp(0, 127) as u8
            };
            let bit = 1u8 << (day_idx as usize);
            let toggled = cur ^ bit;
            // Keep at least 1 day selected so the habit is always due on some day.
            let next = if toggled == 0 { cur } else { toggled };
            {
                let mut st = state.borrow_mut();
                let _transaction = begin_change(&mut st);
                if for_edit == 1 {
                    st.edit_days_mask = next;
                } else {
                    st.new_days_mask = next;
                }
            }
            if for_edit == 1 {
                w.set_edit_days_mask(next as i32);
            } else {
                w.set_new_days_mask(next as i32);
            }
        });
    }

    // Status Filter tabs
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_set_filter(move |filter| {
            let mut st = state.borrow_mut();
            let _transaction = begin_change(&mut st);
            st.active_filter = filter;
            if let Some(w) = weak.upgrade() {
                w.set_nav_hidden(false);
                sync_ui(&w, &mut st);
            }
        });
    }

    // Category Filter chips
    {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        window.on_set_category_filter(move |cat| {
            let mut st = state.borrow_mut();
            let _transaction = begin_change(&mut st);
            st.category_filter = cat;
            if let Some(w) = weak.upgrade() {
                w.set_nav_hidden(false);
                sync_ui(&w, &mut st);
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
                let _transaction = begin_change(&mut st);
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
                let _transaction = begin_change(&mut st);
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
                let _transaction = begin_change(&mut st);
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
        window.on_toggle_streak_freeze(move || {
            {
                let mut st = state.borrow_mut();
                let _transaction = begin_change(&mut st);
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
                let _transaction = begin_change(&mut st);
                st.extra.quiet_hours_enabled = !st.extra.quiet_hours_enabled;
                let en = st.extra.quiet_hours_enabled;
                let sh = st.extra.quiet_start_hour;
                let eh = st.extra.quiet_end_hour;
                let app_ref = st.android_app.clone();
                if save_and_stamp(&mut st) {
                    set_android_quiet_hours(app_ref.as_ref(), en, sh, eh);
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
        window.on_adjust_quiet_hours(move |which, delta| {
            {
                let mut st = state.borrow_mut();
                let _transaction = begin_change(&mut st);
                if which == 0 {
                    st.extra.quiet_start_hour = (st.extra.quiet_start_hour + delta).rem_euclid(24);
                } else {
                    st.extra.quiet_end_hour = (st.extra.quiet_end_hour + delta).rem_euclid(24);
                }
                let en = st.extra.quiet_hours_enabled;
                let sh = st.extra.quiet_start_hour;
                let eh = st.extra.quiet_end_hour;
                let app_ref = st.android_app.clone();
                if save_and_stamp(&mut st) {
                    set_android_quiet_hours(app_ref.as_ref(), en, sh, eh);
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
        window.on_toggle_daily_summary(move || {
            {
                let mut st = state.borrow_mut();
                let _transaction = begin_change(&mut st);
                st.extra.daily_summary_enabled = !st.extra.daily_summary_enabled;
                let en = st.extra.daily_summary_enabled;
                let h = st.extra.daily_summary_hour;
                let app_ref = st.android_app.clone();
                if save_and_stamp(&mut st) {
                    set_android_daily_summary(app_ref.as_ref(), en, h);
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
        window.on_adjust_summary_hour(move |delta| {
            {
                let mut st = state.borrow_mut();
                let _transaction = begin_change(&mut st);
                st.extra.daily_summary_hour = (st.extra.daily_summary_hour + delta).rem_euclid(24);
                let en = st.extra.daily_summary_enabled;
                let h = st.extra.daily_summary_hour;
                let app_ref = st.android_app.clone();
                if save_and_stamp(&mut st) {
                    set_android_daily_summary(app_ref.as_ref(), en, h);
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
        window.on_restore_default_habits(move || {
            {
                let mut st = state.borrow_mut();
                let _transaction = begin_change(&mut st);
                let next = st.next_id;
                if ensure_requested_habits(&mut st.habits, next, today_epoch_day()) {
                    // Restored defaults can replace queued deletions, including the linked water habit.
                    st.last_deleted.clear();
                    st.toast_timer = None;
                    st.next_id = st
                        .next_id
                        .max(st.habits.iter().map(|h| h.id).max().unwrap_or(0) + 1);
                    st.stats_dirty = true;
                    if save_and_stamp(&mut st) {
                        reconcile(&st, &st.habits);
                    }
                }
            }
            if let Some(w) = weak.upgrade() {
                sync_ui(&w, &mut state.borrow_mut());
            }
        });
    }

    call_void_method(state.borrow().android_app.as_ref(), "ready");
    window.run().expect("Failed to run Slint event loop");
    drop(writer());
}

#[cfg(test)]
mod tests {
    #[test]
    fn interval_survives_target_edits_and_pauses() {
        let mut h = sample_habit(1, 4, 1);
        h.days_mask = 2;
        h.rules.insert(0, h.rule());
        h.target = 20;
        h.rules.insert(3, h.rule());
        h.details.status.extend([(6, 1), (8, 0), (10, 2)]);
        assert!(h.is_due_on(2) && h.is_due_on(4) && h.is_due_on(8));
        assert!(!h.is_due_on(3) && !h.is_due_on(6) && !h.is_due_on(10));
    }

    #[test]
    fn monthly_goal_resets_in_new_month() {
        let mut h = sample_habit(2, 5, 1);
        h.days_mask = 2;
        h.progress.extend([(1, 1), (3, 1)]);
        assert!(!h.quota_met(2));
        assert!(h.quota_met(30));
        assert!(!h.quota_met(31));
        assert_eq!(h.rate(0, 30), 100);
        assert_eq!(h.rate(0, 58), 50);
    }
    #[test]
    fn version_five_roundtrip_and_version_three_upgrade() {
        let path = std::env::temp_dir().join(format!("extra-{}.tsv", std::process::id()));
        let mut h = sample_habit(1, 4, 200);
        h.days_mask = 3;
        h.details.unit = "pages".into();
        h.details.description = "read\tmore\nbooks".into();
        h.details.status.extend([(10, 1), (12, 0)]);
        h.details.reminders = parse_times("12:00, 18:30").unwrap();
        h.progress.insert(3, 120);
        let mut prefs = ExtraPrefs::default();
        prefs
            .options
            .drafts
            .insert(3, (1, "unfinished\n#study".into()));
        prefs.options.pins.insert(4);
        prefs.options.compact = true;
        let flags = (true, true, true, true, true, true, false);
        save_habits(Some(&path), &[h], true, &BTreeMap::new(), flags, &prefs).unwrap();
        let (habits, _, _, _, extra) = read(&path, 13).unwrap();
        let h = &habits[0];
        assert_eq!(h.count_on(3), 120);
        assert_eq!(h.details.description, "read\tmore\nbooks");
        assert_eq!(h.details.unit, "pages");
        assert_eq!(h.details.reminders, ["12:00", "18:30"]);
        assert_eq!(h.status_on(11), 1);
        assert!(h.is_due_on(12));
        assert_eq!(extra.options.drafts, prefs.options.drafts);
        assert!(extra.options.compact && extra.options.pins.contains(&4));
        save_habits(
            Some(&path),
            &[sample_habit(2, 0, 1)],
            true,
            &BTreeMap::new(),
            flags,
            &ExtraPrefs::default(),
        )
        .unwrap();
        let legacy = fs::read_to_string(&path)
            .unwrap()
            .lines()
            .filter(|s| !s.starts_with("#VIEW") && !s.starts_with("#DETAIL"))
            .collect::<Vec<_>>()
            .join("\n")
            .replace("#VERSION\t6", "#VERSION\t3");
        fs::write(&path, legacy).unwrap();
        assert_eq!(read(&path, 13).unwrap().0[0].id, 2);
        fs::remove_file(path).unwrap();
    }
    use super::*;

    fn sample_habit(id: i32, freq: i32, target: i32) -> Habit {
        Habit {
            id,
            created: 0,
            water: false,
            details: Details::default(),
            sunday: false,
            rules: BTreeMap::new(),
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
    fn info_calendar_distinguishes_missed_rest_pending_and_done() {
        let today = days_from_civil(2026, 12, 23);
        let mut h = sample_habit(1, 0, 2);
        h.created = today - 3;
        h.progress.extend([(today - 3, 2), (today - 1, 1)]);
        h.skipped.insert(today - 2);
        let days = habit_info_days(&h, today);
        assert_eq!(days.len(), 30);
        assert_eq!(days[0].day_num.as_str(), "24");
        assert_eq!(
            days[25..].iter().map(|d| d.status).collect::<Vec<_>>(),
            [0, 3, 2, 1, 4]
        );
        assert!(days[29].is_today);
        h.progress.insert(today, 2);
        assert_eq!(habit_info_days(&h, today)[29].status, 3);
        h.freq = 2;
        assert_eq!(habit_info_days(&h, today)[28].status, 2);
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
        assert_eq!(
            format_short_date(days_from_civil(2026, 12, 13)),
            "Sun, 13 Dec"
        );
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
    fn journal_week_stays_stable_across_month_and_year_boundaries() {
        let today = days_from_civil(2027, 1, 2);
        let week = journal_days(today, today);
        assert_eq!(format_epoch_day(*week.start()), "2026-12-27");
        for day in week.clone() {
            assert_eq!(journal_days(day, today), week);
        }
        assert_eq!(journal_days(today - 7, today), today - 13..=today - 7);
    }

    #[test]
    fn greeting_and_time_are_single_line() {
        assert_eq!(greeting(719), "Good morning");
        assert_eq!(greeting(720), "Good afternoon");
        assert_eq!(greeting(1020), "Good evening");
        assert_eq!(format_12h_inline("20:30").to_uppercase(), "8:30 PM");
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
        let tmp = std::env::temp_dir().join(format!("improved_test_{}.tsv", std::process::id()));
        let day = days_from_civil(2026, 12, 13);

        let mut h = sample_habit(42, 0, 4);
        h.title = "Drink 4L\tWater".to_string();
        h.sort_order = 7;
        h.progress.insert(day, 3);
        h.skipped.insert(day - 1);

        let mut notes = BTreeMap::new();
        notes.insert(day, (4, "Great day\nkeep going".to_string()));

        let extra = ExtraPrefs {
            options: Options::default(),
            high_water: 42,
            user_name: "Rahul".to_string(),
            default_tab: 1,
            week_start_sun: true,
            streak_freeze: false,
            quiet_hours_enabled: true,
            quiet_start_hour: 23,
            quiet_end_hour: 7,
            daily_summary_enabled: true,
            daily_summary_hour: 20,
        };
        save_habits(
            Some(&tmp),
            &[h],
            false,
            &notes,
            (true, true, true, true, true, true, true),
            &extra,
        )
        .unwrap();
        let (loaded, dark_mode, loaded_notes, loaded_prefs, loaded_extra) =
            read(&tmp, day).unwrap();
        assert!(loaded_prefs.6);
        assert_eq!(loaded_extra.user_name, "Rahul");
        assert_eq!(loaded_extra.default_tab, 1);
        assert!(loaded_extra.week_start_sun);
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
    #[test]
    fn freeze_protects_yesterday_and_best_survives_reset() {
        let mut h = sample_habit(1, 0, 1);
        let monday = days_from_civil(2026, 12, 7);
        h.progress.insert(monday, 1);
        assert_eq!(h.current_streak(monday + 2), 1);
        assert_eq!(h.current_streak_with_freeze(monday + 2, false), 0);
        h.progress.insert(monday + 2, 1);
        assert_eq!(h.streaks(monday, monday + 4, true), (0, 2));
        for day in monday..monday + 400 {
            h.progress.insert(day, 1);
        }
        assert_eq!(h.current_streak(monday + 399), 400);
    }
    #[test]
    fn weekly_quota_and_rest_days() {
        let mon = days_from_civil(2026, 12, 7);
        let mut h = sample_habit(1, 2, 1);
        for d in [mon, mon + 2, mon + 4] {
            h.progress.insert(d, 1);
        }
        assert_eq!(h.rate(mon, mon + 6), 100);
        assert_eq!(h.week(mon + 6), mon);
        h.sunday = true;
        assert_eq!(h.week(mon + 6), mon + 6);
        let mut daily_habit = sample_habit(2, 0, 1);
        daily_habit.progress.insert(mon + 6, 1);
        let mut skipped = sample_habit(4, 0, 1);
        skipped.skipped.insert(mon + 6);
        assert_eq!(
            daily(&[daily_habit, sample_habit(3, 1, 1), skipped], mon + 6),
            (1, 1)
        );
    }
    #[test]
    fn dated_rules_and_new_habit_rates() {
        let mut h = sample_habit(1, 0, 1);
        h.created = 100;
        h.progress.insert(100, 1);
        h.rules.insert(100, h.rule());
        h.target = 4;
        h.rules.insert(101, h.rule());
        assert_eq!(h.rate(94, 100), 100);
        assert_eq!(h.rate(94, 101), 50);
        assert_eq!(h.total_checkins(), 1);
    }
    #[test]
    fn default_restore_reserves_undo_ids() {
        let mut habits = seed_habits(100);
        let removed = habits.pop().unwrap();
        ensure_requested_habits(&mut habits, removed.id + 1, 100);
        assert!(habits.iter().all(|h| h.id != removed.id));
    }
    #[test]
    fn local_day_changes_at_midnight_and_after_offset_change() {
        assert_eq!(epoch_day_at(66599, 19800), 0);
        assert_eq!(epoch_day_at(66600, 19800), 1);
        assert_eq!(epoch_day_at(66600, -3600), 0);
    }
}

#[cfg(test)]
mod reflection_test;

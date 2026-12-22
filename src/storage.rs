use super::*;
use std::io::{self, Write};
use std::sync::atomic::AtomicU64;
use std::sync::{Mutex, MutexGuard};

type Prefs = (bool, bool, bool, bool, bool, bool, bool);
type Snapshot = (
    Vec<Habit>,
    bool,
    BTreeMap<i64, (i32, String)>,
    Prefs,
    ExtraPrefs,
);
// Hold off receiver mutations while an unsaved UI edit awaits retry.
static UNSAVED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(super) fn set_pending_save(value: bool) {
    UNSAVED.store(value, Ordering::Release);
}
static WRITER: Mutex<()> = Mutex::new(());
static VERSION: AtomicU64 = AtomicU64::new(0);
static IMPORT: AtomicU64 = AtomicU64::new(0);
// The writer guard serializes dispatch as well as receiver and import transactions.
// Keep at most one snapshot in flight. A subsequent transaction joins it first.
static PENDING: Mutex<Option<std::thread::JoinHandle<bool>>> = Mutex::new(None);
pub(super) fn pending_error() -> bool {
    UNSAVED.load(Ordering::Acquire)
}
pub(super) fn queue_save(st: &mut AppState) -> bool {
    if st.blocked || st.unsaved || pending_error() {
        return save_and_stamp(st);
    }
    st.extra.high_water = st.next_id - 1;
    let snapshot = (
        st.habits.clone(),
        st.dark_mode,
        st.daily_notes.clone(),
        (
            st.haptics_enabled,
            st.reminders_enabled,
            st.water_reminders_enabled,
            true,
            true,
            st.onboarding_done,
            st.group_by_slot,
        ),
        st.extra.clone(),
    );
    let previous = PENDING.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(prev) = previous {
        if !prev.join().unwrap_or(false) {
            set_pending_save(true);
            return save_and_stamp(st);
        }
    }
    let path = st.save_path.clone();
    let task = std::thread::Builder::new()
        .name("habit-save".into())
        .spawn(move || {
            let ok = save_habits(
                path.as_deref(),
                &snapshot.0,
                snapshot.1,
                &snapshot.2,
                snapshot.3,
                &snapshot.4,
            )
            .is_ok();
            set_pending_save(!ok);
            ok
        });
    let Ok(task) = task else {
        return save_and_stamp(st);
    };
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(task);
    true
}
pub(super) fn writer() -> MutexGuard<'static, ()> {
    let lock = WRITER.lock().unwrap_or_else(|e| e.into_inner());
    if PENDING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .is_some_and(|task| !task.join().unwrap_or(false))
    {
        set_pending_save(true);
    }
    lock
}
pub(super) fn version() -> u64 {
    VERSION.load(Ordering::Acquire)
}
pub(super) fn imported() -> u64 {
    IMPORT.load(Ordering::Acquire)
}
const MAX_BYTES: u64 = 32 * 1024 * 1024;

fn atomic_write(path: &Path, data: &[u8]) -> io::Result<()> {
    if data.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("Storage limit exceeded"));
    }
    let tmp = path.with_extension("write.tmp");
    let write_res = (|| -> io::Result<()> {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Some(parent) = path.parent() {
        let _ = fs::File::open(parent).and_then(|dir| dir.sync_all());
    }
    Ok(())
}

fn number(s: &str, low: i32, high: i32) -> Option<i32> {
    s.parse().ok().filter(|v| (low..=high).contains(v))
}
fn flag(s: &str) -> Option<bool> {
    Some(number(s, 0, 1)? == 1)
}
fn date(s: &str) -> Option<i64> {
    Some(number(s, 0, 100_000)? as i64)
}
fn id(s: &str) -> Option<i32> {
    if s.is_empty() || s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    number(s, 1, 1_000_000_000)
}
fn parse(text: &str, today: i64) -> Option<Snapshot> {
    let mut habits = BTreeMap::new();
    let mut notes = BTreeMap::new();
    let mut dark = true;
    let mut prefs = (true, true, true, true, true, false, false);
    let mut extra = ExtraPrefs::default();
    let mut seen = BTreeSet::new();
    let mut metadata = Vec::new();
    let mut expected = None;
    let mut versioned = false;
    let mut ml = false;
    for line in text.lines().filter(|l| !l.is_empty()) {
        if expected.is_some() {
            return None;
        }
        let f: Vec<_> = line.splitn(11, '\t').collect();
        if f[0].starts_with('#')
            && !matches!(
                f[0],
                "#NOTE" | "#RULE" | "#STATUS" | "#DRAFT" | "#PIN" | "#TARGET" | "#REVIEW"
            )
            && !seen.insert((
                f[0],
                if matches!(
                    f[0],
                    "#WATER" | "#DETAIL" | "#HABIT" | "#ORDER" | "#SKIP" | "#DAYS"
                ) {
                    *f.get(1)?
                } else {
                    ""
                },
            ))
        {
            return None;
        }
        match f.as_slice() {
            ["#VERSION", "3" | "4" | "5" | "6", n] => {
                ml = matches!(f[1], "5" | "6");
                versioned = true;
                extra.high_water = number(n, 0, 1_000_000_000)?
            }
            ["#END", h, n] => expected = Some((h.parse::<usize>().ok()?, n.parse::<usize>().ok()?)),
            ["#VIEW", compact, amoled, large, reduced, system, manual, collapse, accent] => {
                let o = &mut extra.options;
                o.compact = flag(compact)?;
                o.amoled = flag(amoled)?;
                o.large = flag(large)?;
                o.reduced = flag(reduced)?;
                o.system = flag(system)?;
                o.manual = flag(manual)?;
                o.collapse = flag(collapse)?;
                o.accent = number(accent, 0, 5)?;
            }
            ["#ICON", icon] => {
                extra.options.app_icon = number(icon, 0, 3)?;
            }
            ["#PIN", d] => {
                if !extra.options.pins.insert(date(d)?) {
                    return None;
                }
            }
            ["#REVIEW", day, worked, difficult, next] => {
                let day = date(day)?;
                if weekday_mon_index(day) != 0
                    || extra
                        .options
                        .weekly_reviews
                        .insert(
                            day,
                            [
                                unescape_field(worked),
                                unescape_field(difficult),
                                unescape_field(next),
                            ],
                        )
                        .is_some()
                {
                    return None;
                }
            }
            ["#DRAFT", d, m, t] => {
                if extra
                    .options
                    .drafts
                    .insert(date(d)?, (number(m, 0, 4)?, unescape_field(t)))
                    .is_some()
                {
                    return None;
                }
            }
            ["#DARK", v] => dark = flag(v)?,
            ["#ONBOARD", v] => prefs.5 = flag(v)?,
            ["#NAME", v] => extra.user_name = unescape_field(v),
            ["#PREFS", a, b, c, d, e, rest @ ..] if rest.len() <= 1 => {
                prefs.0 = flag(a)?;
                prefs.1 = flag(b)?;
                prefs.2 = flag(c)?;
                // Legacy visibility fields remain readable. Search, notes and streaks are always available.
                flag(d)?;
                flag(e)?;
                if let Some(v) = rest.first() {
                    prefs.6 = flag(v)?
                }
            }
            ["#PREFS2", a, b, c, d, e, g, h, i, j] => {
                extra.default_tab = number(a, 0, 1)?;
                extra.week_start_sun = flag(b)?;
                flag(c)?;
                extra.streak_freeze = flag(d)?;
                extra.quiet_hours_enabled = flag(e)?;
                extra.quiet_start_hour = number(g, 0, 23)?;
                extra.quiet_end_hour = number(h, 0, 23)?;
                extra.daily_summary_enabled = flag(i)?;
                extra.daily_summary_hour = number(j, 0, 23)?;
            }
            ["#NOTE", day, mood, rest @ ..] if rest.len() <= 1 => {
                if notes
                    .insert(
                        date(day)?,
                        (
                            number(mood, 0, 4)?,
                            unescape_field(rest.first().unwrap_or(&"")),
                        ),
                    )
                    .is_some()
                {
                    return None;
                }
            }
            ["#WATER" | "#DETAIL" | "#HABIT" | "#ORDER" | "#SKIP" | "#DAYS" | "#RULE"
            | "#STATUS" | "#TARGET", ..] => metadata.push(f),
            _ if (6..=9).contains(&f.len()) => {
                if versioned && f.len() != 9 {
                    return None;
                }
                let key = id(f[0])?;
                let target = if f.len() >= 8 {
                    number(f[4], 1, if ml { 10_000_000 } else { 9999 })?
                } else {
                    1
                };
                let custom_icon = if f.len() == 9 {
                    number(f[5], -1, 8)?
                } else {
                    -1
                };
                let hist = if f.len() == 6 { f[4] } else { f[f.len() - 3] };
                let time = if f.len() == 6 { "" } else { f[f.len() - 2] };
                let custom_time = sanitize_custom_time(time);
                if !time.is_empty() && custom_time.is_empty() {
                    return None;
                }
                let title = unescape_field(f.last()?);
                if title.trim().is_empty() {
                    return None;
                }
                let mut progress = BTreeMap::new();
                if !hist.is_empty() {
                    for item in hist.split(',') {
                        let (day, count) = if let Some((d, c)) = item.split_once(':') {
                            (date(d)?, number(c, 1, if ml { 10_000_000 } else { 9999 })?)
                        } else {
                            (date(item)?, target)
                        };
                        if progress.insert(day, count).is_some() {
                            return None;
                        }
                    }
                }
                let created = progress.keys().next().copied().unwrap_or(today).min(today);
                let water = matches!(
                    title.trim().to_ascii_lowercase().as_str(),
                    "drink 4l water" | "drink water 4l daily"
                );
                let habit = Habit {
                    id: key,
                    title,
                    created,
                    water,
                    details: Details::default(),
                    sunday: false,
                    rules: BTreeMap::new(),
                    category: number(f[1], 0, 4)?,
                    slot: number(f[2], 0, 3)?,
                    freq: number(f[3], 0, 5)?,
                    days_mask: 127,
                    target,
                    custom_icon,
                    custom_time,
                    sort_order: key,
                    progress,
                    skipped: BTreeSet::new(),
                };
                if habits.insert(key, habit).is_some() {
                    return None;
                }
            }
            _ => return None,
        }
    }
    if versioned {
        if expected != Some((habits.len(), notes.len()))
            || !["#DARK", "#NAME", "#PREFS", "#PREFS2", "#ONBOARD"]
                .iter()
                .all(|k| seen.contains(&(*k, "")))
        {
            return None;
        }
    } else if expected.is_some()
        || (habits.is_empty()
            && !["#DARK", "#NAME", "#PREFS", "#PREFS2", "#ONBOARD"]
                .iter()
                .all(|k| seen.contains(&(*k, ""))))
    {
        return None;
    }
    for f in metadata {
        let h = habits.get_mut(&id(f.get(1)?)?)?;
        match f.as_slice() {
            ["#HABIT", _, d, w] => {
                h.created = date(d)?;
                h.water = flag(w)?
            }
            ["#WATER", _, fixed, interval, wake, sleep, serving @ ..] if serving.len() <= 1 => {
                h.details.plan = WaterPlan::parse(fixed, number(interval, 0, 3)?, wake, sleep)?;
                if let Some(value) = serving.first() {
                    let ml = number(value, 250, 1000)?;
                    if !matches!(ml, 250 | 500 | 750 | 1000) {
                        return None;
                    }
                    h.details.serving_ml = Some(ml);
                }
            }
            ["#DETAIL", _, u, t, r] => {
                h.details.unit = unescape_field(u);
                h.details.description = unescape_field(t);
                h.details.reminders = parse_times(r)?;
            }
            ["#STATUS", _, d, mode] => {
                if h.details
                    .status
                    .insert(date(d)?, number(mode, 0, 2)?)
                    .is_some()
                {
                    return None;
                }
            }
            ["#ORDER", _, n] => h.sort_order = number(n, 0, i32::MAX)?,
            ["#SKIP", _, days] => {
                for day in days.split(',') {
                    let d = date(day)?;
                    if !h.skipped.insert(d) {
                        return None;
                    }
                }
            }
            ["#DAYS", _, mask] => h.days_mask = number(mask, 1, 127)? as u8,
            ["#TARGET", _, day, target] => {
                if h.details
                    .planned_targets
                    .insert(
                        date(day)?,
                        number(target, 1, if ml { 10_000_000 } else { 9999 })?,
                    )
                    .is_some()
                {
                    return None;
                }
            }
            ["#RULE", _, d, freq, mask, target] => {
                let rule = Rule {
                    freq: number(freq, 0, 5)?,
                    mask: number(mask, 1, 127)? as u8,
                    target: number(target, 1, if ml { 10_000_000 } else { 9999 })?,
                };
                if h.rules.insert(date(d)?, rule).is_some() {
                    return None;
                }
            }
            _ => return None,
        }
    }
    let mut linked = false;
    for h in habits.values_mut() {
        if h.rules
            .last_key_value()
            .is_some_and(|(_, rule)| *rule != h.rule())
        {
            return None;
        }
        if (h.freq >= 4 && h.days_mask > 31) || h.rules.values().any(|r| r.freq >= 4 && r.mask > 31)
        {
            return None;
        }
        let key = h.id.to_string();
        if versioned
            && (!seen.contains(&("#HABIT", key.as_str()))
                || (h.freq == 3 && !seen.contains(&("#DAYS", key.as_str()))))
        {
            return None;
        }
        if h.water && linked {
            if versioned {
                return None;
            }
            h.water = false
        }
        if !h.water
            && (h.target > 9999
                || h.progress.values().any(|n| *n > 9999)
                || h.details.planned_targets.values().any(|n| *n > 9999)
                || h.rules.values().any(|r| r.target > 9999))
        {
            return None;
        }
        if h.details.planned_targets.keys().any(|&day| day < h.created) {
            return None;
        }
        if ml && h.water != seen.contains(&("#WATER", key.as_str())) {
            return None;
        }
        if h.water && !ml {
            h.migrate_water()?;
        }
        linked |= h.water;
        h.sunday = extra.week_start_sun;
        h.skipped.retain(|d| !h.progress.contains_key(d));
        if let Some(d) = h.skipped.first() {
            h.created = h.created.min(*d)
        }
        if let Some(d) = h.progress.keys().next() {
            h.created = h.created.min(*d)
        }
        extra.high_water = extra.high_water.max(h.id);
    }
    Some((habits.into_values().collect(), dark, notes, prefs, extra))
}
pub(super) fn read(path: &Path, today: i64) -> io::Result<Snapshot> {
    if path.metadata()?.len() > MAX_BYTES {
        return Err(io::Error::other("File too large"));
    }
    parse(&fs::read_to_string(path)?, today).ok_or_else(|| io::Error::other("Invalid habit file"))
}
pub(super) fn startup_snapshot(path: Option<&Path>, today: i64) -> (Snapshot, bool) {
    let blocked = match path.map(|p| read(p, today)) {
        Some(Ok(snapshot)) => return (snapshot, false),
        Some(Err(e)) => e.kind() != io::ErrorKind::NotFound,
        None => true,
    };
    let habits = if blocked {
        Vec::new()
    } else {
        seed_habits(today)
    };
    (
        (
            habits,
            true,
            BTreeMap::new(),
            (true, true, true, true, true, blocked, false),
            ExtraPrefs::default(),
        ),
        blocked,
    )
}
pub(super) fn save_habits(
    path: Option<&Path>,
    habits: &[Habit],
    dark_mode: bool,
    daily_notes: &BTreeMap<i64, (i32, String)>,
    prefs: (bool, bool, bool, bool, bool, bool, bool),
    extra: &ExtraPrefs,
) -> io::Result<()> {
    let path = path.ok_or_else(|| io::Error::other("Storage unavailable"))?;
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let (haptics, reminders, water, streaks, show_note, onboarded, group_by_slot) = prefs;
    if extra.high_water > 1_000_000_000 || habits.iter().any(|h| h.id > 1_000_000_000) {
        return Err(io::Error::other("No more habit IDs available"));
    }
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
        1, // Reserved search visibility field in older backups.
        if extra.streak_freeze { 1 } else { 0 },
        if extra.quiet_hours_enabled { 1 } else { 0 },
        extra.quiet_start_hour.clamp(0, 23),
        extra.quiet_end_hour.clamp(0, 23),
        if extra.daily_summary_enabled { 1 } else { 0 },
        extra.daily_summary_hour.clamp(0, 23),
    );
    content.insert_str(0, &format!("#VERSION\t6\t{}\n", extra.high_water));
    let o = &extra.options;
    content.push_str(&format!(
        "#VIEW\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        o.compact as u8,
        o.amoled as u8,
        o.large as u8,
        o.reduced as u8,
        o.system as u8,
        o.manual as u8,
        o.collapse as u8,
        o.accent
    ));
    if o.app_icon != 0 {
        content.push_str(&format!("#ICON\t{}\n", o.app_icon.clamp(0, 3)));
    }
    for d in &o.pins {
        content.push_str(&format!("#PIN\t{d}\n"));
    }
    for (d, (m, t)) in &o.drafts {
        content.push_str(&format!("#DRAFT\t{d}\t{m}\t{}\n", escape_field(t)));
    }
    for (day, answers) in &o.weekly_reviews {
        content.push_str(&format!(
            "#REVIEW\t{day}\t{}\t{}\t{}\n",
            escape_field(&answers[0]),
            escape_field(&answers[1]),
            escape_field(&answers[2])
        ));
    }
    for h in habits {
        content.push_str(&format!(
            "#DETAIL\t{}\t{}\t{}\t{}\n",
            h.id,
            escape_field(&h.details.unit),
            escape_field(&h.details.description),
            h.details.reminders.join(",")
        ));
        if h.water {
            let p = &h.details.plan;
            content.push_str(&format!(
                "#WATER\t{}\t{}\t{}\t{}\t{}",
                h.id, p.fixed, p.interval, p.wake, p.sleep
            ));
            if let Some(ml) = h.details.serving_ml {
                content.push_str(&format!("\t{ml}"));
            }
            content.push('\n');
        }
        for (day, target) in &h.details.planned_targets {
            content.push_str(&format!("#TARGET\t{}\t{day}\t{target}\n", h.id));
        }
        for (d, mode) in &h.details.status {
            content.push_str(&format!("#STATUS\t{}\t{d}\t{mode}\n", h.id));
        }
        content.push_str(&format!(
            "#HABIT\t{}\t{}\t{}\n",
            h.id,
            h.created,
            u8::from(h.water)
        ));
        for (d, r) in &h.rules {
            content.push_str(&format!(
                "#RULE\t{}\t{}\t{}\t{}\t{}\n",
                h.id, d, r.freq, r.mask, r.target
            ));
        }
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
    let notes = daily_notes
        .values()
        .filter(|(m, t)| *m > 0 || !t.trim().is_empty())
        .count();
    content.push_str(&format!("#END\t{}\t{}\n", habits.len(), notes));
    atomic_write(path, content.as_bytes())
}

// All callers, including Android receivers running without an activity, share this lock.
// A nonzero result is success. Preview/restore report the habit count plus one.
fn operation(path: &Path, day: i64, action: i32, key: i32, minute: i32) -> io::Result<i32> {
    let _lock = writer();
    if action == 1 || action == 2 {
        let candidate = path.with_extension("import");
        let mut snapshot = read(&candidate, day)?;
        if let Ok(current) = read(path, day) {
            snapshot.4.high_water = snapshot.4.high_water.max(current.4.high_water);
        }
        if action == 2 {
            let previous = path.with_extension("previous");
            let old = match path.metadata() {
                Ok(meta) => {
                    if meta.len() > MAX_BYTES {
                        return Err(io::Error::other("File too large"));
                    }
                    let bytes = fs::read(path)?;
                    atomic_write(&previous, &bytes)?;
                    Some(bytes)
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(e) => return Err(e),
            };
            let (habits, dark, notes, prefs, extra) = &snapshot;
            save_habits(Some(path), habits, *dark, notes, *prefs, extra)?;
            if let Err(e) = read(path, day) {
                if let Some(bytes) = old {
                    atomic_write(path, &bytes)?;
                } else {
                    let _ = fs::remove_file(path);
                }
                return Err(e);
            }
            set_pending_save(false);
            IMPORT.fetch_add(1, Ordering::Release);
            VERSION.fetch_add(1, Ordering::Release);
        }
        return Ok(snapshot.0.len() as i32 + 1);
    }
    if UNSAVED.load(Ordering::Acquire) {
        return Ok(0);
    }
    let (mut habits, dark, notes, prefs, extra) = read(path, day)?;
    let Some(h) = habits.iter_mut().find(|h| h.id == key) else {
        return Ok(0);
    };
    if h.status_on(day) != 0
        || (action != 5 && (!prefs.1 || (h.water && !prefs.2)))
        || h.is_completed_today(day)
    {
        return Ok(0);
    }
    if action == 3 {
        return Ok(i32::from(
            h.is_due_on(day) && !h.quota_met(day) && (!h.water || h.details.plan.awake(minute)),
        ));
    }
    if !matches!(action, 4 | 5)
        || day < h.created
        || (action == 5 && (!h.is_due_on(day) || h.quota_met(day)))
    {
        return Ok(0);
    }
    h.skipped.remove(&day);
    let target = h.at(day).target;
    let serving = h.details.serving_ml.unwrap_or(250);
    h.progress.insert(
        day,
        if h.water {
            (h.count_on(day) + serving).min(target)
        } else {
            target
        },
    );
    save_habits(Some(path), &habits, dark, &notes, prefs, &extra)?;
    VERSION.fetch_add(1, Ordering::Release);
    Ok(1)
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_com_app_improved_HabitStore_transact<'a>(
    mut env: jni::EnvUnowned<'a>,
    _: jni::objects::JClass<'a>,
    path: jni::objects::JString<'a>,
    day: i64,
    action: i32,
    key: i32,
    minute: i32,
) -> i32 {
    env.with_env(|_| -> jni::errors::Result<i32> {
        Ok(operation(Path::new(&path.to_string()), day, action, key, minute).unwrap_or(0))
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROW: &str = "5000\t0\t0\t0\t4\t-1\t\t07:30\tDrink 4L Water\n";
    #[test]
    fn plans_and_weekly_reviews_survive_a_backup_round_trip() {
        let path = fixture("weekly-review-and-plans");
        let (mut habits, dark, notes, prefs, mut extra) = read(&path, 100).unwrap();
        habits[0].details.planned_targets.insert(107, 5000);
        let week = 100 - weekday_mon_index(100) as i64;
        extra.options.weekly_reviews.insert(
            week,
            [
                "Walked\nmore".into(),
                "Late\tstart".into(),
                "Plan ahead".into(),
            ],
        );
        save_habits(Some(&path), &habits, dark, &notes, prefs, &extra).unwrap();
        let (habits, _, _, _, saved) = read(&path, 100).unwrap();
        assert_eq!(habits[0].at(106).target, 4000);
        assert_eq!(habits[0].at(107).target, 5000);
        assert_eq!(saved.options.weekly_reviews, extra.options.weekly_reviews);
    }

    #[test]
    fn old_visibility_settings_do_not_disable_core_features() {
        let input =
            format!("{ROW}#PREFS\t0\t0\t0\t0\t0\t1\n#PREFS2\t1\t1\t0\t0\t0\t22\t6\t0\t21\n");
        let (_, _, _, prefs, extra) = parse(&input, 100).unwrap();
        assert!(prefs.3 && prefs.4 && prefs.6);
        assert!(!prefs.0 && !prefs.1 && !prefs.2);
        assert_eq!(extra.default_tab, 1);
        assert!(!extra.streak_freeze);
    }
    #[test]
    fn v4_converts_dated_targets_and_intake_once() {
        let path = fixture("v4-water");
        let (mut habits, dark, notes, prefs, extra) = read(&path, 100).unwrap();
        let h = &mut habits[0];
        h.created = 90;
        h.target = 4;
        h.details.unit = "L".into();
        h.rules.insert(
            90,
            Rule {
                target: 2,
                ..h.rule()
            },
        );
        h.rules.insert(100, h.rule());
        h.progress.extend([(90, 2), (100, 3)]);
        save_habits(Some(&path), &habits, dark, &notes, prefs, &extra).unwrap();
        let v4 = fs::read_to_string(&path)
            .unwrap()
            .lines()
            .filter(|l| !l.starts_with("#WATER"))
            .collect::<Vec<_>>()
            .join("\n")
            .replace("#VERSION\t6", "#VERSION\t4");
        fs::write(&path, v4).unwrap();
        for _ in 0..2 {
            let (saved, _, _, _, _) = read(&path, 100).unwrap();
            assert_eq!(saved[0].at(90).target, 2000);
            assert_eq!(saved[0].count_on(90), 2000);
            assert_eq!(saved[0].count_on(100), 3000);
            assert_eq!(saved[0].target, 4000);
            save_habits(Some(&path), &saved, dark, &notes, prefs, &extra).unwrap();
        }
    }
    fn fixture(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("habit-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("habits_v2.tsv");
        fs::write(&path, ROW).unwrap();
        path
    }
    #[test]
    fn read_failure_does_not_seed_or_overwrite() {
        let path = fixture("bad");
        fs::write(&path, "#DARK\t1").unwrap();
        let (snapshot, blocked) = startup_snapshot(Some(&path), 100);
        assert!(blocked && snapshot.0.is_empty());
        assert_eq!(fs::read_to_string(path).unwrap(), "#DARK\t1");
    }
    #[test]
    fn reject_partial_or_malformed_imports() {
        for bad in [
            "#DARK\t1",
            "#SKIP\t99\t1",
            "1\t0\t0\t0\t2\t-1\tinvalid\t12:00\tTest",
            "1\t0\t0\t0\t2\t-1\t1:1\t25:00\tTest",
            "1\t0\t0\t0\t2\t-1\t-100000000:1\t12:00\tTest",
            "2147483647\t0\t0\t0\t\tTest",
            "#VERSION\t3\t1\n1\t0\t0\t0\t\tTest",
        ] {
            assert!(parse(bad, 100).is_none(), "{bad}");
        }
        assert!(parse(&format!("{ROW}{ROW}"), 100).is_none());
        assert!(parse(&format!("{ROW}#SKIP\t77\t100"), 100).is_none());
        assert!(parse("1\t0\t0\t0\t99\tLegacy", 100).is_some());
    }
    #[test]
    fn failed_temp_write_preserves_live_file() {
        let path = fixture("write");
        let tmp = path.with_extension("write.tmp");
        fs::create_dir_all(&tmp).unwrap();
        assert!(atomic_write(&path, b"replacement").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), ROW);
        fs::remove_dir(tmp).unwrap();
    }
    #[test]
    fn restore_keeps_previous_and_supports_empty() {
        let path = fixture("restore");
        let candidate = path.with_extension("import");
        fs::write(&candidate, "#DARK\t1").unwrap();
        assert!(operation(&path, 100, 2, 0, 0).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), ROW);
        let prefs = (true, true, true, true, true, true, false);
        save_habits(
            Some(&candidate),
            &[],
            true,
            &BTreeMap::new(),
            prefs,
            &ExtraPrefs::default(),
        )
        .unwrap();
        assert_eq!(operation(&path, 100, 1, 0, 0).unwrap(), 1);
        assert_eq!(operation(&path, 100, 2, 0, 0).unwrap(), 1);
        assert!(read(&path, 100).unwrap().0.is_empty());
        assert_eq!(
            fs::read_to_string(path.with_extension("previous")).unwrap(),
            ROW
        );
    }
    #[test]
    fn water_upgrade_and_overnight_delivery() {
        let path = fixture("water-upgrade");
        let (mut habits, dark, notes, prefs, extra) = read(&path, 100).unwrap();
        let h = &mut habits[0];
        assert_eq!(h.target, 4000);
        h.target = 2250;
        assert_eq!(h.details.serving_ml, None);
        h.details.serving_ml = Some(500);
        h.details.plan = WaterPlan::parse("07:15,11:30,16:00,21:00", 2, "21:00", "05:00").unwrap();
        h.progress.insert(100, 2175);
        save_habits(Some(&path), &habits, dark, &notes, prefs, &extra).unwrap();
        let saved = read(&path, 100).unwrap().0.remove(0);
        assert_eq!(saved.details.plan, habits[0].details.plan);
        assert_eq!(saved.target, 2250);
        assert_eq!(saved.details.serving_ml, Some(500));
        assert_eq!(operation(&path, 100, 3, 5000, 300).unwrap(), 0);
        assert_eq!(operation(&path, 100, 3, 5000, 1260).unwrap(), 1);
        assert_eq!(operation(&path, 100, 5, 5000, 1260).unwrap(), 1);
        assert_eq!(read(&path, 100).unwrap().0[0].count_on(100), 2250);
        assert_eq!(operation(&path, 100, 3, 5000, 1380).unwrap(), 0);
        assert_eq!(operation(&path, 101, 3, 5000, 60).unwrap(), 1);
    }
    #[test]
    fn concurrent_water_actions_preserve_time_and_remove_only_todays_skip() {
        let path = fixture("concurrent");
        fs::write(&path, format!("{ROW}#SKIP\t5000\t99,100\n")).unwrap();
        assert_eq!(operation(&path, 100, 3, 5000, 720).unwrap(), 0);
        std::thread::scope(|scope| {
            for _ in 0..16 {
                scope.spawn(|| assert_eq!(operation(&path, 100, 4, 5000, 720).unwrap(), 1));
            }
        });
        let h = read(&path, 100).unwrap().0.remove(0);
        assert_eq!(h.count_on(100), 4000);
        assert_eq!(h.custom_time, "07:30");
        assert_eq!(h.skipped, BTreeSet::from([99]));
        assert_eq!(operation(&path, 100, 3, 5000, 720).unwrap(), 0);
    }
    #[test]
    fn backup_size_boundaries() {
        let path = fixture("size");
        let f = fs::OpenOptions::new().write(true).open(&path).unwrap();
        f.set_len(MAX_BYTES + 1).unwrap();
        assert!(read(&path, 100).is_err());
        let data = vec![b'a'; MAX_BYTES as usize];
        atomic_write(&path, &data).unwrap();
        assert_eq!(path.metadata().unwrap().len(), MAX_BYTES);
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn reject_leading_zero_ids_and_validate_target_bounds() {
        assert!(parse("01\t0\t0\t0\t1\t-1\t\t\tDup", 100).is_none());
        assert!(parse("+1\t0\t0\t0\t1\t-1\t\t\tPlus", 100).is_none());
        let path = fixture("target-bounds");
        let (mut habits, dark, notes, prefs, extra) = read(&path, 100).unwrap();
        habits[0].details.planned_targets.insert(105, 12_000);
        save_habits(Some(&path), &habits, dark, &notes, prefs, &extra).unwrap();
        let (saved, ..) = read(&path, 100).expect("v5 water target > 9999 should parse");
        assert_eq!(saved[0].details.planned_targets.get(&105), Some(&12_000));
        let non_water = format!("{ROW}#TARGET\t5000\t100\t12000\n");
        assert!(parse(&non_water, 100).is_none());
        // Also verify a v5 non-water habit with #TARGET > 9999 is rejected.
        let v5_path = fixture("target-bounds-nonwater");
        let (mut habits, dark, notes, prefs, extra) = read(&v5_path, 100).unwrap();
        habits[0].water = false;
        habits[0].target = 1;
        habits[0].details.planned_targets.insert(105, 12_000);
        save_habits(Some(&v5_path), &habits, dark, &notes, prefs, &extra).unwrap();
        assert!(read(&v5_path, 100).is_err());
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&v5_path);
    }
    #[test]
    fn restore_into_missing_live_file_leaves_no_previous() {
        let dir = std::env::temp_dir().join(format!("habit-{}-restore-new", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("habits_v2.tsv");
        let candidate = path.with_extension("import");
        fs::write(&candidate, ROW).unwrap();
        assert_eq!(operation(&path, 100, 2, 0, 0).unwrap(), 2);
        assert!(path.exists());
        assert!(!path.with_extension("previous").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_com_app_improved_HabitStore_widget<'a>(
    mut env: jni::EnvUnowned<'a>,
    _: jni::objects::JClass<'a>,
    path: jni::objects::JString<'a>,
    day: i64,
) -> jni::objects::JString<'a> {
    env.with_env(|env| -> jni::errors::Result<_> {
        let _lock = writer();
        let Ok((habits, ..)) = read(Path::new(&path.to_string()), day) else {
            return env.new_string("");
        };
        let (done, total) = daily(&habits, day);
        let (key, title, water) = habits
            .iter()
            .find(|h| h.is_due_on(day) && !h.quota_met(day) && !h.is_completed_today(day))
            .map_or((0, "Today".to_string(), false), |h| {
                let label = if h.water {
                    format!("Water · {}/{} ml", h.count_on(day), h.at(day).target)
                } else {
                    h.title.clone()
                };
                (h.id, label, h.water)
            });
        env.new_string(format!("{key}\t{done}/{total}\t{water}\t{title}"))
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

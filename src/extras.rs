use super::*;

pub(super) fn parse_times(raw: &str) -> Option<Vec<String>> {
    let mut times = Vec::new();
    if raw.trim().is_empty() {
        return Some(times);
    }
    for item in raw.split(',') {
        let time = sanitize_custom_time(item);
        if time.is_empty() || times.contains(&time) || times.len() >= 2 {
            return None;
        }
        times.push(time);
    }
    Some(times)
}

pub(super) fn field_date(raw: &str) -> Option<i64> {
    let t = raw.trim();
    if t.len() != 10
        || !t.bytes().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
    {
        return None;
    }
    let y = t[..4].parse().ok()?;
    let m = t[5..7].parse().ok()?;
    let d = t[8..].parse().ok()?;
    if !(1970..=2240).contains(&y) || !(1..=12).contains(&m) || d == 0 || d > days_in_month(y, m) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

pub(super) fn read_fields(w: &MainWindow, primary: &str) -> Option<Details> {
    let Some(times) =
        parse_times(&w.get_more_times()).filter(|times| !times.iter().any(|t| t == primary))
    else {
        w.set_field_error("Use up to two distinct times, e.g. 12:00, 18:30".into());
        return None;
    };
    w.set_field_error("".into());
    Some(Details {
        unit: w.get_goal_unit().trim().chars().take(24).collect(),
        description: w.get_habit_description().trim().to_string(),
        reminders: times,
        ..Details::default()
    })
}

pub(super) fn read_goal_count(window: &MainWindow) -> Option<i32> {
    let count = window
        .get_goal_count()
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|value| (1..=9999).contains(value));
    if count.is_none() {
        window.set_field_error("Enter a whole daily goal from 1 to 9999.".into());
    }
    count
}

pub(super) fn sync_options(w: &MainWindow, st: &AppState) {
    let o = &st.extra.options;
    let theme = w.global::<Theme>();
    theme.set_large(o.large);
    theme.set_reduced(o.reduced);
    theme.set_compact(o.compact);
    theme.set_amoled(o.amoled);
    theme.set_accent_index(o.accent);
    theme.set_app_icon(o.app_icon);
    w.set_follow_system(o.system);
    w.set_manual_order(o.manual);
    w.set_hide_done(o.collapse);
    w.set_can_undo_note(st.note_undo.is_some());
    w.set_prompt(
        [
            "What made today easier?",
            "What would you try differently?",
            "What gave you energy?",
            "What did you learn?",
            "What are you grateful for?",
            "What got in the way?",
            "What small win do you want to remember?",
        ][weekday_mon_index(st.selected_day)]
        .into(),
    );
}

#[cfg(target_os = "android")]
pub(super) fn connect(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    let weak = window.as_weak();
    let data = state.clone();
    window.on_change_option(move |key| {
        let Some(w) = weak.upgrade() else { return };
        let mut st = data.borrow_mut();
        if key == "lock" {
            call_void_method(st.android_app.as_ref(), "lockOptions");
            return;
        }
        if key == "vibration" {
            call_void_method(st.android_app.as_ref(), "vibrationOptions");
            return;
        }
        if key == "exact-alarm" {
            call_void_method(st.android_app.as_ref(), "openExactAlarmSettings");
            return;
        }
        let _tx = begin_change(&mut st);
        match key.as_str() {
            "dark" | "light" => st.dark_mode = key == "dark",
            "time" | "manual" | "group" => st.group_by_slot = key == "group",
            _ => {}
        }
        let o = &mut st.extra.options;
        match key.as_str() {
            "compact" => o.compact = !o.compact,
            "large" => o.large = !o.large,
            "amoled" => o.amoled = !o.amoled,
            "reduced" => o.reduced = !o.reduced,
            "dark" | "light" | "system" => o.system = key == "system",
            "manual" | "time" | "group" => o.manual = key == "manual",
            "collapse" => o.collapse = !o.collapse,
            "accent0" | "accent1" | "accent2" | "accent3" | "accent4" | "accent5" => {
                if let Some(idx) = key
                    .strip_prefix("accent")
                    .and_then(|s| s.parse::<i32>().ok())
                {
                    o.accent = idx.clamp(0, 5);
                } else {
                    return;
                }
            }
            "icon0" | "icon1" | "icon2" | "icon3" => {
                if let Some(idx) = key.strip_prefix("icon").and_then(|s| s.parse::<i32>().ok()) {
                    let idx = idx.clamp(0, 3);
                    o.app_icon = idx;
                    // Auto-select matching accent color for the chosen icon
                    o.accent = match idx {
                        0 => 0, // Sunset -> Orange (#f97316)
                        1 => 5, // Emerald -> Green (#22c55e)
                        2 => 2, // Indigo -> Violet (#a78bfa)
                        3 => 1, // Daylight -> Sky/Teal (#38bdf8)
                        _ => 0,
                    };
                    call_set_app_icon(st.android_app.as_ref(), idx);
                } else {
                    return;
                }
            }
            _ => return,
        }
        if st.extra.options.manual {
            st.group_by_slot = false;
        }
        save_and_stamp(&mut st);
        sync_ui(&w, &mut st)
    });

    let weak = window.as_weak();
    let data = state.clone();
    window.on_habit_status(move |id, status| {
        let Some(w) = weak.upgrade() else { return };
        let mut st = data.borrow_mut();
        let prev_restore = st.restore;
        let _tx = begin_change(&mut st);
        if st.restore != prev_restore {
            w.set_show_edit(false);
            sync_ui(&w, &mut st);
            return;
        }
        if let Some(h) = st.habits.iter_mut().find(|h| h.id == id) {
            h.details
                .status
                .insert(today_epoch_day(), status.clamp(0, 2));
            st.stats_dirty = true;
            if save_and_stamp(&mut st) {
                reconcile(&st, &st.habits)
            }
            w.set_show_edit(false);
            sync_ui(&w, &mut st)
        }
    });

    let weak = window.as_weak();
    let data = state.clone();
    window.on_drop_habit(move |id, delta| {
        let Some(w) = weak.upgrade() else { return };
        if delta == 0 {
            return;
        }
        use slint::Model;
        let mut ids: Vec<_> = w.get_habits().iter().map(|item| item.id).collect();
        let mut st = data.borrow_mut();
        let prev_restore = st.restore;
        let _tx = begin_change(&mut st);
        if st.restore != prev_restore {
            sync_ui(&w, &mut st);
            return;
        }
        if let Some(pos) = ids.iter().position(|i| *i == id) {
            let max_idx = ids.len().saturating_sub(1) as i32;
            let to = (pos as i32).saturating_add(delta).clamp(0, max_idx) as usize;
            if to == pos {
                return;
            }
            let visible: BTreeSet<_> = ids.iter().copied().collect();
            ids.remove(pos);
            ids.insert(to, id);
            let mut remaining: Vec<_> = st
                .habits
                .iter()
                .filter(|h| !visible.contains(&h.id))
                .collect();
            remaining.sort_by_key(|h| (h.sort_order, h.id));
            ids.extend(remaining.iter().map(|h| h.id));
            let order: BTreeMap<_, _> = ids
                .iter()
                .enumerate()
                .map(|(i, id)| (*id, i as i32))
                .collect();
            for h in &mut st.habits {
                if let Some(rank) = order.get(&h.id) {
                    h.sort_order = *rank
                }
            }
            st.extra.options.manual = true;
            st.group_by_slot = false;
            save_and_stamp(&mut st);
            sync_ui(&w, &mut st);
        }
    });
    let weak = window.as_weak();
    let data = state.clone();
    window.on_pin_note(move |date| {
        let Some(d) = parse_epoch_day(&date) else {
            return;
        };
        let mut st = data.borrow_mut();
        let _tx = begin_change(&mut st);
        if !st.extra.options.pins.remove(&d) {
            st.extra.options.pins.insert(d);
        }
        save_and_stamp(&mut st);
        if let Some(w) = weak.upgrade() {
            sync_reflections(&w, &st)
        }
    });
    let weak = window.as_weak();
    let data = state.clone();
    window.on_search_notes(move || {
        if let Some(w) = weak.upgrade() {
            sync_reflections(&w, &data.borrow())
        }
    });
    let weak = window.as_weak();
    let data = state.clone();
    window.on_draft(move |mood, text| {
        let mut st = data.borrow_mut();
        let _tx = begin_change(&mut st);
        let d = st.note_edit_day;
        if d == 0 {
            return;
        }
        let clean = text.trim().to_string();
        let draft = (mood.clamp(0, 4), clean);
        if st.daily_notes.get(&d) == Some(&draft) || (draft.0 == 0 && draft.1.is_empty()) {
            if st.extra.options.drafts.remove(&d).is_none() {
                return;
            }
        } else {
            if st.extra.options.drafts.get(&d) == Some(&draft) {
                return;
            }
            st.extra.options.drafts.insert(d, draft);
        }
        let ok = queue_save(&mut st);
        if let Some(w) = weak.upgrade() {
            w.set_save_error(!ok)
        }
    });
    let weak = window.as_weak();
    let data = state.clone();
    window.on_undo_note(move || {
        let Some(w) = weak.upgrade() else { return };
        let mut st = data.borrow_mut();
        let _tx = begin_change(&mut st);
        if let Some((d, n, pinned)) = st.note_undo.take() {
            if pinned {
                st.extra.options.pins.insert(d);
            }
            st.extra.options.drafts.remove(&d);
            if st.note_edit_day == d {
                w.set_edit_mood(n.0);
                w.set_edit_note_text(n.1.as_str().into());
            }
            st.daily_notes.insert(d, n);
            st.stats_dirty = true;
            save_and_stamp(&mut st);
            sync_ui(&w, &mut st);
        }
    });
    let weak = window.as_weak();
    let data = state.clone();
    window.on_use_range(move |from, to| {
        let Some(w) = weak.upgrade() else { return };
        let mut st = data.borrow_mut();
        let _transaction = begin_change(&mut st);
        let from_trimmed = from.trim();
        let to_trimmed = to.trim();
        let range = field_date(from_trimmed)
            .zip(field_date(to_trimmed))
            .filter(|(a, b)| a <= b && *b <= today_epoch_day());
        if range.is_none() {
            w.set_range_message("Use YYYY-MM-DD, ending today or earlier.".into());
            return;
        }
        st.range = range;
        st.graph_days = -1;
        st.stats_dirty = true;
        w.set_range_message(format!("{from_trimmed} – {to_trimmed}").into());
        sync_ui(&w, &mut st);
    });
}

pub(super) fn range_report(habits: &[Habit], start: i64, end: i64) -> String {
    let mut text = format!(
        "Improved · {} – {}\n",
        format_epoch_day(start),
        format_epoch_day(end)
    );
    for h in habits {
        let (done, due) = h.rate_counts(start, end);
        if due > 0 {
            text.push_str(&format!("\n{} · {}%", h.title, calc_percent(done, due)));
        }
    }
    text
}

#[test]
fn shared_report_uses_selected_dates_and_excludes_inactive_habits() {
    let mut habits = seed_habits(0);
    let first = habits.remove(0);
    let mut active = first.clone();
    active.title = "Walk".into();
    active.freq = 0;
    active.target = 1;
    active.progress.extend([(0, 1), (2, 1)]);
    let mut future = first;
    future.created = 3;
    let text = range_report(&[active, future], 1, 2);
    assert_eq!(text, "Improved · 1970-01-02 – 1970-01-03\n\nWalk · 50%");
}

use super::*;

fn correct_checkin(habit: &mut Habit, day: i64, count: i32, skip: bool) -> bool {
    if day < habit.created || habit.status_on(day) != 0 {
        return false;
    }
    habit.progress.remove(&day);
    habit.skipped.remove(&day);
    if skip {
        habit.skipped.insert(day);
    } else if count > 0 {
        habit.progress.insert(day, count);
    }
    true
}

#[cfg(target_os = "android")]
pub(super) fn connect(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    let editor = Rc::new(std::cell::Cell::new((0, 0)));
    let weak = window.as_weak();
    let data = state.clone();
    let selected = editor.clone();
    window.on_open_habit_tool(move |mode, id, date| {
        let Some(w) = weak.upgrade() else { return };
        let st = data.borrow();
        let Some(h) = st.habits.iter().find(|h| h.id == id) else {
            return;
        };
        let today = today_epoch_day();
        let day = if mode == 1 {
            let Some(day) = field_date(&date).filter(|&d| d <= today) else {
                return;
            };
            day
        } else {
            today
        };
        selected.set((id, day));
        w.set_tool_title(h.title.as_str().into());
        w.set_tool_date(format_epoch_day(if mode == 2 { today + 7 } else { day }).into());
        w.set_tool_value(
            if mode == 1 {
                h.count_on(day)
            } else {
                h.at(day).target
            }
            .to_string()
            .into(),
        );
        w.set_tool_goal(h.at(day).target);
        w.set_tool_unit(if h.water {
            "ml".into()
        } else {
            h.details.unit.as_str().into()
        });
        w.set_tool_skipped(h.is_skipped_on(day));
        w.set_tool_hint(if mode == 2 {
            upcoming_targets(h, today).into()
        } else {
            "".into()
        });
        w.set_tool_error("".into());
        if mode == 3 {
            w.set_tool_value("".into());
        }
        w.set_show_habit_info(false);
        w.set_habit_tool(mode);
    });

    let weak = window.as_weak();
    let data = state.clone();
    window.on_save_habit_tool(move |action| {
        let Some(w) = weak.upgrade() else { return };
        w.set_tool_success(false);
        let (id, day) = editor.get();
        let mut st = data.borrow_mut();
        let _transaction = begin_change(&mut st);
        let today = today_epoch_day();
        if w.get_habit_tool() == 3 {
            let time = sanitize_custom_time(&w.get_tool_value());
            let Some(minutes) = (!time.is_empty())
                .then(|| time_sort_key(&time))
                .filter(|&m| m > local_minutes())
            else {
                w.set_tool_error("Enter a later time today (HH:MM).".into());
                return;
            };
            if !st.reminders_enabled
                || !st.habits.iter().any(|h| {
                    h.id == id
                        && h.is_due_on(today)
                        && !h.quota_met(today)
                        && !h.is_completed_today(today)
                        && (!h.water || st.water_reminders_enabled)
                })
            {
                w.set_tool_error("No due reminder to move today.".into());
                return;
            }
            if st
                .habits
                .iter()
                .any(|habit| habit.id == id && habit.water && !habit.details.plan.awake(minutes))
            {
                w.set_tool_error("Choose a time inside your water reminder window.".into());
                return;
            }
            let msg = move_reminder(st.android_app.as_ref(), id, minutes);
            if msg.is_empty() {
                w.set_habit_tool(0);
            } else {
                w.set_tool_error(msg.into());
            }
            return;
        }

        let Some(h) = st.habits.iter_mut().find(|h| h.id == id) else {
            return;
        };
        match w.get_habit_tool() {
            1 => {
                let maximum = if h.water { 10_000_000 } else { 9999 };
                let count = match action {
                    1 => h.at(day).target,
                    2 | 3 => 0,
                    _ => {
                        let Some(count) = w
                            .get_tool_value()
                            .trim()
                            .parse::<i32>()
                            .ok()
                            .filter(|c| (0..=maximum).contains(c))
                        else {
                            w.set_tool_error("Enter a valid whole number.".into());
                            return;
                        };
                        count
                    }
                };
                if day > today || !correct_checkin(h, day, count, action == 2) {
                    w.set_tool_error("This habit was inactive on that date.".into());
                    return;
                }
            }
            2 => {
                let Some(date) =
                    field_date(&w.get_tool_date()).filter(|&d| d > today && d >= h.created)
                else {
                    w.set_tool_error(
                        "Enter a future date on or after habit start (YYYY-MM-DD).".into(),
                    );
                    return;
                };
                if action == 4 {
                    if h.details.planned_targets.remove(&date).is_none() {
                        w.set_tool_error("There is no target change on that date.".into());
                        return;
                    }
                } else {
                    let max_target = if h.water { 10_000_000 } else { 9999 };
                    let Some(target) = w
                        .get_tool_value()
                        .trim()
                        .parse::<i32>()
                        .ok()
                        .filter(|n| (1..=max_target).contains(n))
                    else {
                        w.set_tool_error(
                            format!("Enter a whole target from 1 to {max_target}.").into(),
                        );
                        return;
                    };
                    h.details.planned_targets.insert(date, target);
                }
                w.set_tool_hint(upcoming_targets(h, today).into());
            }
            _ => return,
        }
        st.stats_dirty = true;
        if save_and_stamp(&mut st) {
            if w.get_habit_tool() == 2 {
                w.set_tool_success(true);
                w.set_tool_error("Target schedule saved.".into());
            } else {
                w.set_habit_tool(0);
            }
        } else {
            w.set_tool_error("Save failed. Retry when storage is available.".into());
        }
        sync_ui(&w, &mut st);
    });

    let review_week = Rc::new(std::cell::Cell::new(0));
    let weak = window.as_weak();
    let data = state.clone();
    let selected = review_week.clone();
    window.on_open_weekly_review(move |offset| {
        let Some(w) = weak.upgrade() else { return };
        let today = today_epoch_day();
        let current = (today - weekday_mon_index(today) as i64).max(4);
        let week = if offset == 0 {
            current
        } else {
            (selected.get() + 7 * i64::from(offset)).clamp(4, current)
        };
        selected.set(week);
        let st = data.borrow();
        let answers = st
            .extra
            .options
            .weekly_reviews
            .get(&week)
            .cloned()
            .unwrap_or_default();
        let (done, due) = (week..=(week + 6).min(today))
            .map(|day| daily(&st.habits, day))
            .fold((0, 0), |(a, b), (done, due)| (a + done, b + due));
        let short = |day| {
            let (_, m, d) = format_epoch_day_parts(day);
            format!(
                "{} {d}",
                MONTHS_SHORT
                    .get(m.saturating_sub(1) as usize)
                    .copied()
                    .unwrap_or("")
            )
        };
        w.set_tool_title(format!("{} – {}", short(week), short(week + 6)).into());
        w.set_tool_hint(format!("{done}/{due} scheduled check-ins").into());
        w.set_review_worked(answers[0].as_str().into());
        w.set_review_difficult(answers[1].as_str().into());
        w.set_review_next(answers[2].as_str().into());
        w.set_review_can_advance(week < current);
        w.set_review_edited(false);
        w.set_tool_error("".into());
        w.set_habit_tool(4);
    });

    let weak = window.as_weak();
    let data = state.clone();
    window.on_save_weekly_review(move || {
        let Some(w) = weak.upgrade() else { return };
        w.set_tool_success(false);
        let answers = [
            w.get_review_worked(),
            w.get_review_difficult(),
            w.get_review_next(),
        ]
        .map(|answer| answer.trim().to_string());
        if answers.iter().any(|answer| answer.chars().count() > 1000) {
            w.set_tool_error("Use up to 1,000 characters per answer.".into());
            return;
        }
        let mut st = data.borrow_mut();
        let _transaction = begin_change(&mut st);
        let week = review_week.get();
        if !(4..=today_epoch_day()).contains(&week) {
            return;
        }
        if answers.iter().all(String::is_empty) {
            st.extra.options.weekly_reviews.remove(&week);
        } else {
            st.extra.options.weekly_reviews.insert(week, answers);
        }
        st.stats_dirty = true;
        if save_and_stamp(&mut st) {
            w.set_review_edited(false);
            w.set_tool_success(true);
            w.set_tool_error("Review saved.".into());
        } else {
            w.set_tool_error("Save failed. Retry when storage is available.".into());
        }
        sync_ui(&w, &mut st);
    });
}

fn upcoming_targets(habit: &Habit, today: i64) -> String {
    habit
        .details
        .planned_targets
        .iter()
        .filter(|(day, _)| **day > today)
        .map(|(day, count)| format!("{}  ·  {count}", format_epoch_day(*day)))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correction_keeps_checkin_states_exclusive() {
        let mut habit = seed_habits(100).remove(0);
        assert!(!correct_checkin(&mut habit, 99, 1, false));
        assert!(correct_checkin(&mut habit, 100, 0, true));
        assert!(habit.is_skipped_on(100));
        assert!(correct_checkin(&mut habit, 100, 1, false));
        assert!(!habit.is_skipped_on(100));
        assert!(habit.is_completed_today(100));
        assert!(correct_checkin(&mut habit, 100, 0, false));
        assert!(!habit.is_completed_today(100));
        habit.details.status.insert(101, 1);
        assert!(!correct_checkin(&mut habit, 101, 1, false));
    }

    #[test]
    fn a_planned_target_preserves_prior_completion() {
        let mut habit = seed_habits(100).remove(0);
        habit.progress.extend([(101, 1), (108, 1)]);
        habit.details.planned_targets.insert(107, 2);
        assert!(habit.is_completed_today(101));
        assert_eq!(habit.at(106).target, 1);
        assert_eq!(habit.at(107).target, 2);
        assert!(!habit.is_completed_today(108));
        assert_eq!(habit.at(0).target, 1);
    }
}

use super::*;

/// Earliest habit creation day (fallback: `today`).
/// Deliberately excludes `daily_notes` so old journal entries don't stretch habit charts.
fn first_habit_day(habits: &[Habit], today: i64) -> i64 {
    habits
        .iter()
        .map(|h| h.created)
        .min()
        .unwrap_or(today)
        .min(today)
}

/// Quota-aware completion totals across all habits for `[start, end]`, matching `Habit::rate`.
pub(super) fn range_totals(habits: &[Habit], start: i64, end: i64) -> (i32, i32) {
    if start > end {
        return (0, 0);
    }
    habits
        .iter()
        .map(|h| h.rate_counts(start, end))
        .fold((0, 0), |(a, b), (c, d)| (a + c, b + d))
}

/// Quota-aware per-day `(done, due)` for daily heatmaps, activity grid, and 80% streak.
/// Uncompleted weekly/monthly quota habits are treated as rest/pending days until their period closes
/// with the quota unmet, so 3x/week and monthly goals aren't penalized on off days.
pub(super) fn habit_day_status(habits: &[Habit], day: i64, today: i64) -> (i32, i32) {
    let mut done = 0;
    let mut due = 0;
    for h in habits {
        if !h.is_due_on(day) {
            continue;
        }
        if h.is_completed_today(day) {
            done += 1;
            due += 1;
        } else if matches!(h.at(day).freq, 2 | 5) {
            let (_, period_end, quota) = h.period(day);
            if period_end < today && h.period_done(day, today) < quota {
                due += 1;
            }
        } else {
            due += 1;
        }
    }
    (done, due)
}

/// Unified status level shared by bars and monthly calendar:
/// `0` = no data / future / pending today (0%), `1` = 1–49%, `2` = 50–79%, `3` = 80%+,
/// `4` = missed past due day (0%).
fn day_level(done: i32, due: i32, is_future: bool, is_today: bool) -> i32 {
    if is_future || due == 0 {
        0
    } else if done == 0 {
        if is_today {
            0
        } else {
            4
        }
    } else {
        status_level(calc_percent(done, due), true)
    }
}

/// Consecutive active days with >= 80% due completion, skipping rest days (`due == 0`)
/// and allowing `today` to still be in progress.
pub(super) fn overall_current_streak(habits: &[Habit], first_day: i64, today: i64) -> i32 {
    let mut streak = 0i32;
    let mut cursor = today;
    while cursor >= first_day {
        let (done, due) = habit_day_status(habits, cursor, today);
        if due == 0 {
            cursor -= 1;
            continue;
        }
        if calc_percent(done, due) >= 80 {
            streak += 1;
            cursor -= 1;
        } else if cursor == today {
            cursor -= 1;
        } else {
            break;
        }
    }
    streak
}

/// Splits `[start, end]` into up to 30 balanced contiguous `(b_start, b_end)` buckets.
/// Remainder days are assigned to the oldest buckets so recent days stay maximally granular.
pub(super) fn compute_bucket_ranges(start: i64, end: i64) -> Vec<(i64, i64)> {
    if start > end {
        return Vec::new();
    }
    let span = end - start + 1;
    let bar_count = span.min(30);
    let base = span / bar_count;
    let rem = span % bar_count;
    let mut buckets = Vec::with_capacity(bar_count as usize);
    let mut cursor = start;
    for i in 0..bar_count {
        let size = base + i64::from(i < rem);
        let b_end = cursor + size - 1;
        buckets.push((cursor, b_end));
        cursor = b_end + 1;
    }
    buckets
}

fn format_day_month_short(day: i64) -> String {
    let (_, m, d) = format_epoch_day_parts(day);
    let mo = MONTHS_SHORT
        .get(m.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("");
    if mo.is_empty() {
        format!("{d}")
    } else {
        format!("{d} {mo}")
    }
}

fn format_axis_label(
    b_start: i64,
    b_end: i64,
    bar_count: usize,
    span: i64,
    offset_from_end: usize,
) -> String {
    if bar_count <= 7 && b_start == b_end {
        return day_initial(b_end).to_string();
    }
    if bar_count <= 14 {
        let (_, _, dom) = format_epoch_day_parts(b_end);
        return format!("{dom}");
    }
    if offset_from_end.is_multiple_of(5) {
        if span > 30 {
            format_day_month_short(b_end)
        } else {
            let (_, _, dom) = format_epoch_day_parts(b_end);
            format!("{dom}")
        }
    } else {
        String::new()
    }
}

fn format_range_label(b_start: i64, b_end: i64) -> String {
    if b_start == b_end {
        format_epoch_day(b_end)
    } else {
        format!(
            "{} – {}",
            format_short_date(b_start),
            format_short_date(b_end)
        )
    }
}

fn format_mood_bar_meta(
    b_start: i64,
    b_end: i64,
    log_count: i32,
    notes: &BTreeMap<i64, (i32, String)>,
) -> (String, String) {
    if b_start == b_end {
        let note = notes.get(&b_end).map(|v| v.1.clone()).unwrap_or_default();
        (format_short_date(b_end), note)
    } else {
        let range_str = format!(
            "{} – {}",
            format_short_date(b_start),
            format_short_date(b_end)
        );
        let note = if log_count == 1 {
            "1 log".to_string()
        } else if log_count > 1 {
            format!("{log_count} logs")
        } else {
            String::new()
        };
        (range_str, note)
    }
}

fn format_delta(current: Option<i32>, previous: Option<i32>) -> (String, i32) {
    match (current, previous) {
        (Some(cur), Some(prev)) => {
            let diff = cur - prev;
            if diff > 0 {
                (format!("+{diff}% vs prev"), 1)
            } else if diff < 0 {
                (format!("{diff}% vs prev"), -1)
            } else {
                ("Same as prev".to_string(), 0)
            }
        }
        (Some(_), None) => ("No prior data".to_string(), 0),
        _ => (String::new(), 0),
    }
}

fn week_start_index(day: i64, week_start_sun: bool) -> usize {
    if week_start_sun {
        (weekday_mon_index(day) + 1) % 7
    } else {
        weekday_mon_index(day)
    }
}

fn format_day_habit_status(h: &Habit, day: i64) -> String {
    if h.is_skipped_on(day) {
        return "Skipped".to_string();
    }
    let cnt = h.count_on(day);
    let tgt = h.at(day).target;
    if tgt > 1 {
        let unit = if h.water { "ml" } else { h.details.unit.trim() };
        if unit.is_empty() {
            format!("{cnt}/{tgt}")
        } else {
            format!("{cnt}/{tgt} {unit}")
        }
    } else if cnt >= tgt {
        "Done".to_string()
    } else {
        "Missed".to_string()
    }
}

pub(super) fn refresh_selected_day(window: &MainWindow, state: &AppState, today: i64) {
    let cd = state.selected_cal_day;
    if cd <= 0 {
        window.set_selected_cal_date(SharedString::from(""));
        window.set_selected_day_label(SharedString::from(""));
        window.set_cal_day_habits(ModelRc::new(VecModel::from(Vec::<DayHabitDetail>::new())));
        return;
    }
    let date_str = format_epoch_day(cd);
    let (done_total, due_total) = habit_day_status(&state.habits, cd, today);
    let label = format_short_date(cd);
    let summary = if due_total == 0 {
        if cd == today {
            format!("{label}  ·  Rest / pending")
        } else {
            format!("{label}  ·  Rest day")
        }
    } else {
        format!("{label}  ·  {done_total}/{due_total} done")
    };
    window.set_selected_cal_date(SharedString::from(date_str));
    window.set_selected_day_label(SharedString::from(summary));
    let mut day_items: Vec<DayHabitDetail> = state
        .habits
        .iter()
        .filter(|h| h.is_due_on(cd) || h.is_skipped_on(cd) || h.count_on(cd) > 0)
        .map(|h| {
            let skipped = h.is_skipped_on(cd);
            let cnt = h.count_on(cd);
            let tgt = h.at(cd).target;
            let completed = !skipped && cnt >= tgt;
            DayHabitDetail {
                id: h.id,
                title: SharedString::from(h.title.as_str()),
                category: h.category,
                color_id: if h.custom_icon >= 0 {
                    -1
                } else {
                    pick_color_id(&h.title)
                },
                icon_id: if h.custom_icon >= 0 {
                    h.custom_icon
                } else {
                    pick_icon_id(&h.title, h.category)
                },
                water: h.water,
                completed,
                skipped,
                status: SharedString::from(format_day_habit_status(h, cd)),
            }
        })
        .collect();
    day_items.sort_by_key(|a| std::cmp::Reverse(a.completed));
    window.set_cal_day_habits(ModelRc::new(VecModel::from(day_items)));
}

pub(super) fn refresh_calendar(window: &MainWindow, state: &AppState, today: i64) {
    let month_name = MONTHS
        .get((state.cal_month.saturating_sub(1)) as usize)
        .copied()
        .unwrap_or("Month");
    window.set_calendar_month_label(SharedString::from(format!(
        "{month_name} {}",
        state.cal_year
    )));
    let (ty, tm, _) = format_epoch_day_parts(today);
    window.set_calendar_is_current_month(state.cal_year == ty && state.cal_month == tm);

    let first_day = days_from_civil(state.cal_year, state.cal_month, 1);
    let leading_blanks = week_start_index(first_day, state.extra.week_start_sun);
    let dim = days_in_month(state.cal_year, state.cal_month) as usize;
    let last_day = first_day + dim as i64 - 1;

    let mut heat_cells = Vec::with_capacity(42);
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
        let (done_day, due_day) = if is_future {
            (0, 0)
        } else {
            habit_day_status(&state.habits, day, today)
        };
        heat_cells.push(HeatmapCell {
            level: day_level(done_day, due_day, is_future, is_today),
            day_num: SharedString::from(format!("{d}")),
            date_str: SharedString::from(format_epoch_day(day)),
            done_count: done_day,
            is_today,
            in_month: true,
            is_future,
        });
    }

    let (month_done, month_due) = if first_day <= today {
        range_totals(&state.habits, first_day, last_day.min(today))
    } else {
        (0, 0)
    };
    window.set_month_rate(calc_percent(month_done, month_due));
    window.set_heatmap(ModelRc::new(VecModel::from(heat_cells)));
    refresh_selected_day(window, state, today);
}

fn build_completion_bars(
    state: &AppState,
    buckets: &[(i64, i64)],
    span: i64,
    today: i64,
) -> (Vec<DailyBarItem>, String) {
    let count = buckets.len();
    let items: Vec<DailyBarItem> = buckets
        .iter()
        .enumerate()
        .map(|(i, &(b_start, b_end))| {
            let offset_from_end = count - 1 - i;
            let (done_cnt, due_total) = range_totals(&state.habits, b_start, b_end);
            let pct = calc_percent(done_cnt, due_total);
            let is_today_bucket = b_start <= today && today <= b_end;
            let only_today = b_start == today && b_end == today;
            let level = day_level(done_cnt, due_total, b_start > today, only_today);
            DailyBarItem {
                label: SharedString::from(format_axis_label(
                    b_start,
                    b_end,
                    count,
                    span,
                    offset_from_end,
                )),
                date_str: SharedString::from(format_range_label(b_start, b_end)),
                done_count: done_cnt,
                due_count: due_total,
                percent: pct,
                level,
                is_today: is_today_bucket,
            }
        })
        .collect();
    let default_label = items
        .last()
        .map(|bar| {
            format!(
                "{}  ·  {} / {} completed ({}%)",
                bar.date_str, bar.done_count, bar.due_count, bar.percent
            )
        })
        .unwrap_or_default();
    (items, default_label)
}

fn build_mood_section(
    state: &AppState,
    buckets: &[(i64, i64)],
    span: i64,
    today: i64,
) -> (Vec<MoodBarItem>, String, [i32; 4], i32) {
    let count = buckets.len();
    let mut mood_sum = 0i32;
    let mut mood_cnt = 0i32;
    let mut dist = [0i32; 4];

    let items: Vec<MoodBarItem> = buckets
        .iter()
        .enumerate()
        .map(|(i, &(b_start, b_end))| {
            let offset_from_end = count - 1 - i;
            let (mut sum, mut n) = (0i32, 0i32);
            for (m, _) in state.daily_notes.range(b_start..=b_end).map(|(_, v)| v) {
                if (1..=4).contains(m) {
                    sum += *m;
                    n += 1;
                    dist[(*m - 1) as usize] += 1;
                }
            }
            mood_sum += sum;
            mood_cnt += n;
            let mood = if n > 0 { (sum + n / 2) / n } else { 0 };
            let (date_str, note) = format_mood_bar_meta(b_start, b_end, n, &state.daily_notes);
            MoodBarItem {
                label: SharedString::from(format_axis_label(
                    b_start,
                    b_end,
                    count,
                    span,
                    offset_from_end,
                )),
                date_str: SharedString::from(date_str),
                mood,
                percent: mood * 25,
                mood_label: SharedString::from(mood_name(mood)),
                note: SharedString::from(note),
                is_today: b_start <= today && today <= b_end,
            }
        })
        .collect();

    let avg_label = if mood_cnt == 0 {
        "No mood logs yet".to_string()
    } else {
        let avg = mood_sum as f32 / mood_cnt as f32;
        format!("Avg · {}", mood_name(avg.round() as i32))
    };
    (items, avg_label, dist, mood_cnt)
}

fn build_breakdowns(
    habits: &[Habit],
    start: i64,
    end: i64,
    today: i64,
    freeze: bool,
) -> (Vec<HabitStatItem>, Vec<CategoryStatItem>, i32) {
    let mut best_streak = 0i32;
    let mut cat_totals = [(0i32, 0i32); 5];
    let mut habit_stats = Vec::new();

    for h in habits {
        let (streak, best) = h.streaks(h.created, today, freeze);
        best_streak = best_streak.max(best);
        let (done, due) = h.rate_counts(start, end);
        if due == 0 {
            continue;
        }
        let cat_idx = (h.category.clamp(0, 4)) as usize;
        cat_totals[cat_idx].0 += done;
        cat_totals[cat_idx].1 += due;
        habit_stats.push(HabitStatItem {
            id: h.id,
            title: SharedString::from(h.title.as_str()),
            category: h.category,
            icon_id: if h.custom_icon >= 0 {
                h.custom_icon
            } else {
                pick_icon_id(&h.title, h.category)
            },
            rate: calc_percent(done, due),
            streak,
            ratio_label: SharedString::from(format!("{done}/{due}")),
        });
    }
    habit_stats.sort_by(|a, b| {
        b.rate
            .cmp(&a.rate)
            .then_with(|| b.streak.cmp(&a.streak))
            .then_with(|| a.title.as_str().cmp(b.title.as_str()))
    });

    let mut category_stats: Vec<CategoryStatItem> = cat_totals
        .iter()
        .enumerate()
        .filter(|(_, (_, due))| *due > 0)
        .map(|(idx, &(done, due))| CategoryStatItem {
            category: idx as i32,
            label: SharedString::from(CATEGORIES[idx]),
            done_count: done,
            due_count: due,
            rate: calc_percent(done, due),
        })
        .collect();
    category_stats.sort_by(|a, b| {
        b.rate
            .cmp(&a.rate)
            .then_with(|| a.category.cmp(&b.category))
    });

    (habit_stats, category_stats, best_streak)
}

pub(super) fn refresh(window: &MainWindow, state: &mut AppState, today: i64, sel_day: i64) {
    let (completed, selected_total) = daily(&state.habits, sel_day);
    window.set_selected_total(selected_total);
    window.set_selected_done_count(completed);
    if state.stats_dirty {
        window.set_current_streak(overall_current_streak(
            &state.habits,
            first_habit_day(&state.habits, today),
            today,
        ));
    }
    let should_recompute_stats = window.get_show_stats() && state.stats_dirty;
    if !should_recompute_stats {
        return;
    }
    state.stats_dirty = false;

    let first_day = first_habit_day(&state.habits, today);

    window.set_total_checkins(state.habits.iter().map(|h| h.total_checkins() as i32).sum());

    refresh_calendar(window, state, today);

    let (raw_start, end) = report_range(state, today);
    let clamped_start = raw_start.max(first_day).min(end);
    let habit_span = (end - clamped_start + 1).max(1);
    let habit_buckets = compute_bucket_ranges(clamped_start, end);
    let max_bucket = habit_buckets
        .iter()
        .map(|(s, e)| (e - s + 1) as i32)
        .max()
        .unwrap_or(1);
    window.set_bucket_days(max_bucket);

    let (period_done, period_due) = range_totals(&state.habits, clamped_start, end);
    let period_rate = calc_percent(period_done, period_due);
    let prev_end = clamped_start - 1;
    let prev_start = prev_end - (habit_span - 1);
    let (prev_done, prev_due) = if prev_end >= first_day {
        range_totals(&state.habits, prev_start.max(first_day), prev_end)
    } else {
        (0, 0)
    };
    let (delta_label, delta_dir) = format_delta(
        (period_due > 0).then_some(period_rate),
        (prev_due > 0).then(|| calc_percent(prev_done, prev_due)),
    );
    window.set_period_rate(period_rate);
    window.set_period_delta_label(SharedString::from(delta_label));
    window.set_period_delta_dir(delta_dir);
    window.set_period_summary_label(SharedString::from(if period_due > 0 {
        format!("{period_done}/{period_due} due")
    } else {
        "No habits due".to_string()
    }));

    let (weekly_bars, default_bar_label) =
        build_completion_bars(state, &habit_buckets, habit_span, today);
    if habit_span <= 7 {
        if let Some(best) = weekly_bars
            .iter()
            .filter(|b| b.done_count > 0)
            .max_by_key(|b| b.percent)
        {
            if let Some(day) = parse_epoch_day(&best.date_str) {
                window.set_period_summary_label(
                    format!(
                        "Best · {} {}%",
                        WEEKDAYS_SHORT[weekday_mon_index(day)],
                        best.percent
                    )
                    .into(),
                );
            }
        }
    }
    window.set_weekly_bars(ModelRc::new(VecModel::from(weekly_bars)));
    window.set_selected_bar_label(SharedString::from(default_bar_label));

    // Mood range keeps early journal notes visible on "All" without stretching habit bars.
    let note_floor = state
        .daily_notes
        .first_key_value()
        .map(|(&k, _)| k)
        .unwrap_or(first_day)
        .min(first_day);
    let mood_clamped_start = if state.range.is_none() && state.graph_days == 0 {
        note_floor.min(end)
    } else if state.range.is_some() {
        raw_start.max(note_floor).min(end)
    } else {
        raw_start.min(end)
    };
    let mood_span = (end - mood_clamped_start + 1).max(1);
    let mood_buckets = compute_bucket_ranges(mood_clamped_start, end);
    let (mood_bars, avg_mood_label, mood_dist, mood_total) =
        build_mood_section(state, &mood_buckets, mood_span, today);
    window.set_selected_mood_label("".into());
    window.set_mood_bars(ModelRc::new(VecModel::from(mood_bars)));
    window.set_avg_mood_label(SharedString::from(avg_mood_label));
    window.set_mood_counts(ModelRc::new(VecModel::from(mood_dist.to_vec())));
    window.set_mood_total(mood_total);

    let (habit_stats, category_stats, best_streak) = build_breakdowns(
        &state.habits,
        clamped_start,
        end,
        today,
        state.extra.streak_freeze,
    );
    window.set_best_streak(best_streak);
    window.set_habit_stats(ModelRc::new(VecModel::from(habit_stats)));
    window.set_category_stats(ModelRc::new(VecModel::from(category_stats)));

    insights(window, state, today);
}

pub(super) fn report_range(state: &AppState, today: i64) -> (i64, i64) {
    state.range.unwrap_or_else(|| {
        let start = match state.graph_days {
            0 => first_habit_day(&state.habits, today),
            14 => today - 13,
            30 => today - 29,
            _ => today - 6,
        };
        (start, today)
    })
}

fn strongest_weekday_name(weekdays: &[(i32, i32); 7]) -> &'static str {
    const NAMES: [&str; 7] = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];
    let mut best: Option<(usize, i32, i32)> = None;
    for (i, &(done, due)) in weekdays.iter().enumerate() {
        if due <= 0 {
            continue;
        }
        let is_better = match best {
            None => true,
            Some((_, best_done, best_due)) => {
                (done as i64) * (best_due as i64) > (best_done as i64) * (due as i64)
            }
        };
        if is_better {
            best = Some((i, done, due));
        }
    }
    best.map_or("—", |(i, _, _)| NAMES[i])
}

fn most_missed_label(habits: &[Habit], today: i64) -> String {
    habits
        .iter()
        .filter_map(|h| {
            let n = (today - 30..today)
                .filter(|&d| {
                    h.is_due_on(d) && !matches!(h.at(d).freq, 2 | 5) && !h.is_completed_today(d)
                })
                .count();
            (n > 0).then_some((n, &h.title))
        })
        .min_by(|(na, ta), (nb, tb)| nb.cmp(na).then_with(|| ta.cmp(tb)))
        .map_or_else(|| "None".into(), |(n, t)| format!("{t} ({n})"))
}

fn insights(window: &MainWindow, state: &AppState, today: i64) {
    let week = today - weekday_mon_index(today) as i64;
    let completed = state
        .extra
        .options
        .weekly_reviews
        .get(&week)
        .map_or(0, |answers| {
            answers.iter().filter(|a| !a.trim().is_empty()).count()
        });
    let (_, m, d) = format_epoch_day_parts(week);
    let (_, end_m, end_d) = format_epoch_day_parts(week + 6);
    let end_month = if end_m == m {
        String::new()
    } else {
        format!(
            "{} ",
            MONTHS_SHORT
                .get(end_m.saturating_sub(1) as usize)
                .copied()
                .unwrap_or("")
        )
    };
    window.set_review_summary(
        format!(
            "{completed} / 3 prompts completed · {} {d}–{end_month}{end_d}",
            MONTHS_SHORT
                .get(m.saturating_sub(1) as usize)
                .copied()
                .unwrap_or("")
        )
        .into(),
    );

    // Include exactly 52 complete seven-day periods ending today. Calendar
    // week alignment would fill the last column with future days.
    const DAYS: i64 = 52 * 7;
    let start = today - DAYS + 1;
    let mut grid = Vec::with_capacity(DAYS as usize);
    let mut weekdays = [(0i32, 0i32); 7];
    let mut pairs = Vec::new();
    for d in start..=today {
        let (done, due) = habit_day_status(&state.habits, d, today);
        let score = if due == 0 {
            -1
        } else if d == today && done == 0 {
            -2
        } else {
            calc_percent(done, due)
        };
        grid.push(score);
        if due > 0 {
            let pair = &mut weekdays[weekday_mon_index(d)];
            pair.0 += done;
            pair.1 += due;
            let mood = state.daily_notes.get(&d).map_or(0, |v| v.0);
            if mood > 0 {
                pairs.push((mood as f64, calc_percent(done, due) as f64));
            }
        }
    }
    window.set_active_days(grid.iter().filter(|&&score| score > 0).count() as i32);
    window.set_activity_grid(ModelRc::new(VecModel::from(grid)));

    let fmt_rate = |start_day: i64, end_day: i64| {
        let (a, b) = range_totals(&state.habits, start_day, end_day);
        if b > 0 {
            format!("{}%", calc_percent(a, b))
        } else {
            "—".into()
        }
    };

    let weekday = strongest_weekday_name(&weekdays);
    let missed = most_missed_label(&state.habits, today);
    let mut metrics = vec![
        (
            "Last 7 days",
            fmt_rate(today - 6, today),
            format!("Previous week  {}", fmt_rate(today - 13, today - 7)),
        ),
        (
            "Last 30 days",
            fmt_rate(today - 29, today),
            format!("Previous 30 days  {}", fmt_rate(today - 59, today - 30)),
        ),
        (
            "52-week consistency",
            fmt_rate(start, today),
            "Quota-adjusted completion".into(),
        ),
    ];
    if weekday != "—" {
        metrics.push((
            "Strongest weekday",
            weekday.into(),
            "Highest completion rate".into(),
        ));
    }
    if missed != "None" {
        metrics.push(("Most missed", missed, "Last 30 days".into()));
    }
    if let Some(r) = correlation(&pairs) {
        metrics.push((
            "Mood and completion",
            format!("{r:+.2}"),
            format!("Correlation over {} days", pairs.len()),
        ));
    }
    window.set_insights(ModelRc::new(VecModel::from(
        metrics
            .into_iter()
            .map(|(label, value, detail)| TrendMetric {
                label: label.into(),
                value: value.into(),
                detail: detail.into(),
            })
            .collect::<Vec<_>>(),
    )));
}

fn correlation(values: &[(f64, f64)]) -> Option<f64> {
    if values.len() < 5 {
        return None;
    }
    let (x0, y0) = values[0];
    if values.iter().all(|&(a, _)| a == x0) || values.iter().all(|&(_, b)| b == y0) {
        return None;
    }
    let n = values.len() as f64;
    let mean_x = values.iter().map(|(a, _)| a).sum::<f64>() / n;
    let mean_y = values.iter().map(|(_, b)| b).sum::<f64>() / n;
    let (mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0);
    for &(a, b) in values {
        let dx = a - mean_x;
        let dy = b - mean_y;
        xx += dx * dx;
        yy += dy * dy;
        xy += dx * dy;
    }
    let denom = (xx * yy).sqrt();
    (denom > 0.0).then(|| (xy / denom).clamp(-1.0, 1.0))
}

#[cfg(test)]
mod stats_tests {
    use super::*;

    fn mk_habit(id: i32, freq: i32, created: i64, title: &str) -> Habit {
        Habit {
            id,
            created,
            water: false,
            details: Details::default(),
            sunday: false,
            rules: BTreeMap::new(),
            title: title.to_string(),
            category: 0,
            slot: 0,
            custom_time: "07:00".to_string(),
            freq,
            days_mask: 0x7f,
            target: 1,
            custom_icon: -1,
            sort_order: id,
            progress: BTreeMap::new(),
            skipped: BTreeSet::new(),
        }
    }

    #[test]
    fn correlation_needs_variation_and_clamps() {
        assert_eq!(correlation(&[(2., 50.); 8]), None);
        let r = correlation(&[(1., 0.), (1., 0.), (2., 50.), (2., 50.), (3., 100.)]).unwrap();
        assert!((r - 1.0).abs() < 1e-12);
        // Constant fractional floats must still yield None, not NaN or 1.0.
        assert_eq!(correlation(&[(0.1, 0.2); 10]), None);
    }

    #[test]
    fn quota_habits_agree_across_range_and_day_status() {
        let mon = days_from_civil(2026, 12, 7);
        let sun = mon + 6;
        let mut h = mk_habit(1, 2, mon, "Gym 3x");
        h.progress.extend([(mon, 1), (mon + 2, 1), (mon + 4, 1)]);
        assert_eq!(range_totals(&[h.clone()], mon, sun), (3, 3));
        assert_eq!(habit_day_status(&[h.clone()], mon + 1, sun), (0, 0));
        assert_eq!(habit_day_status(&[h], mon + 2, sun), (1, 1));
    }

    #[test]
    fn mid_month_quota_edit_keeps_single_period_bucket() {
        let dec1 = days_from_civil(2026, 12, 1);
        let dec10 = days_from_civil(2026, 12, 10);
        let mut h = mk_habit(1, 5, dec1, "Monthly");
        h.days_mask = 2;
        h.rules.insert(dec1, h.rule());
        h.days_mask = 4;
        h.rules.insert(dec10, h.rule());
        h.progress.extend([(dec1, 1), (dec1 + 1, 1), (dec10, 1)]);
        assert_eq!(h.rate_counts(dec1, dec1 + 30), (3, 4));
    }

    #[test]
    fn overall_streak_skips_rest_days_and_pending_today() {
        let mon = days_from_civil(2026, 12, 7);
        let mut wd = mk_habit(1, 1, mon, "Read"); // weekdays only
        for d in mon..mon + 5 {
            wd.progress.insert(d, 1);
        }
        // Checking on Sunday (Sat/Sun have 0 due) keeps the 5-day streak.
        let sun = mon + 6;
        assert_eq!(overall_current_streak(&[wd.clone()], mon, sun), 5);
        // Checking Monday morning with 0 done today still keeps the 5-day streak.
        let next_mon = mon + 7;
        assert_eq!(overall_current_streak(&[wd.clone()], mon, next_mon), 5);
        // Completing Monday extends the streak to 6.
        wd.progress.insert(next_mon, 1);
        assert_eq!(overall_current_streak(&[wd], mon, next_mon), 6);
    }

    #[test]
    fn day_level_distinguishes_pending_today_from_missed_past() {
        assert_eq!(day_level(0, 3, false, true), 0);
        assert_eq!(day_level(0, 3, false, false), 4);
        assert_eq!(day_level(0, 0, false, false), 0);
        assert_eq!(day_level(1, 3, false, true), 1);
        assert_eq!(day_level(2, 3, false, false), 2);
        assert_eq!(day_level(3, 3, false, false), 3);
    }

    #[test]
    fn buckets_are_balanced_and_cover_exact_range() {
        let buckets = compute_bucket_ranges(100, 130); // 31 days
        assert_eq!(buckets.len(), 30);
        assert_eq!(buckets.first().unwrap().0, 100);
        assert_eq!(buckets.last().unwrap().1, 130);
        for pair in buckets.windows(2) {
            assert_eq!(pair[0].1 + 1, pair[1].0);
        }
        // Every bucket is 1 or 2 days; newest bucket stays 1 day.
        assert_eq!(buckets.first().unwrap().1 - buckets.first().unwrap().0, 1);
        assert_eq!(buckets.last().unwrap().1 - buckets.last().unwrap().0, 0);
    }

    #[test]
    fn mood_meta_avoids_duplicate_end_date_for_buckets() {
        let mon = days_from_civil(2026, 12, 7);
        let mut notes = BTreeMap::new();
        notes.insert(mon, (3, "Good".to_string()));
        let (date_str, note) = format_mood_bar_meta(mon, mon + 1, 1, &notes);
        assert_eq!(date_str, "Mon, 7 Dec – Tue, 8 Dec");
        assert_eq!(note, "1 log");
        let (single_date, single_note) = format_mood_bar_meta(mon, mon, 1, &notes);
        assert_eq!(single_date, "Mon, 7 Dec");
        assert_eq!(single_note, "Good");
    }

    #[test]
    fn breakdowns_exclude_zero_due_habits_and_group_categories() {
        let mut active = mk_habit(1, 0, 10, "Walk");
        active.category = 0;
        active.progress.insert(10, 1);
        let mut paused = mk_habit(2, 0, 10, "Old");
        paused.category = 1;
        paused.details.status.insert(10, 1);
        let (habits, cats, _) = build_breakdowns(&[active, paused], 10, 11, 11, true);
        assert_eq!(habits.len(), 1);
        assert_eq!(habits[0].title.as_str(), "Walk");
        assert_eq!(habits[0].ratio_label.as_str(), "1/2");
        assert_eq!(cats.len(), 1);
        assert_eq!(cats[0].label.as_str(), "Health");
        assert_eq!(cats[0].rate, 50);
    }

    #[test]
    fn delta_week_start_and_quota_exclusion() {
        assert_eq!(format_delta(Some(80), Some(70)), ("+10% vs prev".into(), 1));
        assert_eq!(
            format_delta(Some(60), Some(70)),
            ("-10% vs prev".into(), -1)
        );
        assert_eq!(format_delta(Some(70), Some(70)), ("Same as prev".into(), 0));
        assert_eq!(format_delta(Some(70), None), ("No prior data".into(), 0));

        let sun = days_from_civil(2026, 12, 13);
        assert_eq!(week_start_index(sun, false), 6);
        assert_eq!(week_start_index(sun, true), 0);

        let weekly = mk_habit(1, 2, 0, "Weekly");
        assert_eq!(most_missed_label(&[weekly], 30), "None");
    }

    #[test]
    fn tie_breaking_and_skipped_units_are_deterministic() {
        let mut weekdays = [(0, 0); 7];
        weekdays[0] = (91, 100); // Mon 91%
        weekdays[6] = (91, 100); // Sun 91%
        assert_eq!(strongest_weekday_name(&weekdays), "Monday");

        let mut a = mk_habit(1, 0, 0, "Alpha");
        let mut b = mk_habit(2, 0, 0, "Beta");
        a.target = 5;
        a.details.unit = "pages".into();
        a.progress.insert(1, 3);
        assert_eq!(format_day_habit_status(&a, 1), "3/5 pages");
        b.skipped.insert(1);
        assert_eq!(format_day_habit_status(&b, 1), "Skipped");
        assert_eq!(most_missed_label(&[b, a], 30), "Alpha (30)");
    }
}

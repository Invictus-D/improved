use super::*;
pub(super) fn refresh(window: &MainWindow, state: &mut AppState, today: i64, sel_day: i64) {
    let (completed, selected_total) = daily(&state.habits, sel_day);
    window.set_selected_total(selected_total);
    window.set_selected_done_count(completed);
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
            .map(|h| h.created)
            .chain(state.daily_notes.keys().copied())
            .min()
            .unwrap_or(today)
            .min(today)
    } else {
        today
    };

    if should_recompute_stats {
        window.set_total_checkins(state.habits.iter().map(|h| h.total_checkins() as i32).sum());
        let mut best_streak = 0;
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
            while streak_cursor >= first_active_day {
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
        window.set_calendar_month_label(SharedString::from(format!(
            "{month_name} {}",
            state.cal_year
        )));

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
            let due_habits: Vec<&Habit> =
                state.habits.iter().filter(|h| h.is_due_on(day)).collect();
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
        window.set_current_streak(current_streak);
        window.set_month_rate(month_rate);
        window.set_heatmap(ModelRc::new(VecModel::from(heat_cells)));

        // Selected Stats range (7, 14, 30, or 0 = All since first_active_day)
        let (start, end) = report_range(state, today);
        window.set_selected_mood_label("".into());
        let range_span = end - start + 1;
        let (selected_done, selected_due) = daily(&state.habits, end);
        insights(window, state, today);
        let bucket = (range_span + 29) / 30;
        let bar_days = (range_span + bucket - 1) / bucket;
        window.set_bucket_days(bucket as i32);
        let weekly_bars: Vec<DailyBarItem> = (0..bar_days)
            .rev()
            .map(|offset| {
                let day = end - offset * bucket;
                let (done_cnt, due_total) = ((day - bucket + 1).max(end - range_span + 1)..=day)
                    .map(|d| daily(&state.habits, d))
                    .fold((0, 0), |(a, b), (c, d)| (a + c, b + d));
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
                    date_str: SharedString::from(if bucket == 1 {
                        format_epoch_day(day)
                    } else {
                        format!(
                            "{}–{}",
                            format_short_date((day - bucket + 1).max(start)),
                            format_short_date(day)
                        )
                    }),
                    done_count: done_cnt,
                    due_count: due_total,
                    percent: pct,
                    level,
                    is_today: day == today,
                }
            })
            .collect();
        window.set_weekly_bars(ModelRc::new(VecModel::from(weekly_bars)));
        window.set_selected_bar_label(SharedString::from(format!(
            "{}  ·  {} / {} completed ({}%)",
            format_short_date(end),
            selected_done,
            selected_due,
            calc_percent(selected_done, selected_due)
        )));

        // Mood History Graph over the same selected range (bar_days)
        let mut mood_sum = 0i32;
        let mut mood_cnt = 0i32;
        let mood_bars: Vec<MoodBarItem> = (0..bar_days)
            .rev()
            .map(|offset| {
                let day = end - offset * bucket;
                let start = (day - bucket + 1).max(end - range_span + 1);
                let (mut sum, mut n) = (0, 0);
                for (m, _) in state.daily_notes.range(start..=day).map(|(_, v)| v) {
                    if *m > 0 {
                        sum += *m;
                        n += 1
                    }
                }
                mood_sum += sum;
                mood_cnt += n;
                let mood = if n > 0 { (sum + n / 2) / n } else { 0 };
                let note = if bucket == 1 {
                    state
                        .daily_notes
                        .get(&day)
                        .map(|v| v.1.clone())
                        .unwrap_or_default()
                } else {
                    format!("{} – {}", format_short_date(start), format_short_date(day))
                };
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
                    is_today: day == today,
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

        let effective_start = (end - range_span + 1).max(first_active_day);
        let mut habit_stats: Vec<HabitStatItem> = state
            .habits
            .iter()
            .map(|h| {
                let rate = h.rate(effective_start, end);
                let (streak, best) = h.streaks(h.created, today, state.extra.streak_freeze);
                best_streak = best_streak.max(best);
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
                    streak,
                }
            })
            .collect();
        habit_stats.sort_by(|a, b| b.rate.cmp(&a.rate).then_with(|| b.streak.cmp(&a.streak)));

        window.set_best_streak(best_streak);
        window.set_habit_stats(ModelRc::new(VecModel::from(habit_stats)));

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
                .filter(|h| h.is_due_on(cd) || h.is_skipped_on(cd) || h.count_on(cd) > 0)
                .map(|h| {
                    let cnt = h.count_on(cd);
                    let tgt = h.at(cd).target;
                    DayHabitDetail {
                        id: h.id,
                        title: SharedString::from(h.title.as_str()),
                        category: h.category,
                        icon_id: if h.custom_icon >= 0 {
                            h.custom_icon
                        } else {
                            pick_icon_id(&h.title, h.category)
                        },
                        completed: cnt >= tgt,
                        status: SharedString::from(if h.is_skipped_on(cd) {
                            "Skipped".to_string()
                        } else if tgt > 1 {
                            format!("{cnt}/{tgt}")
                        } else if cnt >= tgt {
                            "Done".to_string()
                        } else {
                            "Missed".to_string()
                        }),
                    }
                })
                .collect();
            day_items.sort_by_key(|a| std::cmp::Reverse(a.completed));
            window.set_cal_day_habits(ModelRc::new(VecModel::from(day_items)));
        } else {
            window.set_selected_cal_date(SharedString::from(""));
            window.set_cal_day_habits(ModelRc::new(VecModel::from(Vec::<DayHabitDetail>::new())));
        }
    }
}

pub(super) fn report_range(state: &AppState, today: i64) -> (i64, i64) {
    state.range.unwrap_or_else(|| {
        let start = match state.graph_days {
            0 => state
                .habits
                .iter()
                .map(|h| h.created)
                .chain(state.daily_notes.keys().copied())
                .min()
                .unwrap_or(today)
                .min(today),
            14 => today - 13,
            30 => today - 29,
            _ => today - 6,
        };
        (start, today)
    })
}

fn insights(window: &MainWindow, state: &AppState, today: i64) {
    let mut grid = vec![];
    let mut weekdays = [(0, 0); 7];
    let start = today - weekday_mon_index(today) as i64 - 364;
    let mut days = Vec::new();
    let mut pairs = Vec::new();
    for d in start..start + 371 {
        let (done, due) = if d > today {
            (0, 0)
        } else {
            daily(&state.habits, d)
        };
        let score = if due == 0 {
            -1
        } else {
            calc_percent(done, due)
        };
        let mood = state.daily_notes.get(&d).map_or(0, |v| v.0);
        grid.push(score);
        if d > today {
            continue;
        }
        days.push((done, due));
        if due > 0 {
            let pair = &mut weekdays[weekday_mon_index(d)];
            pair.0 += done;
            pair.1 += due;
            if mood > 0 {
                pairs.push((mood as f64, score as f64))
            }
        }
    }
    window.set_activity_grid(ModelRc::new(VecModel::from(grid)));
    let rate = |offset: usize, count: usize| {
        let (a, b) = days
            .iter()
            .rev()
            .skip(offset)
            .take(count)
            .fold((0, 0), |(a, b), (x, y)| (a + x, b + y));
        if b > 0 {
            format!("{}%", calc_percent(a, b))
        } else {
            "—".into()
        }
    };
    let weekday = weekdays
        .iter()
        .enumerate()
        .filter(|(_, (_, b))| *b > 0)
        .max_by_key(|(_, (a, b))| calc_percent(*a, *b))
        .map_or("—", |(i, _)| {
            [
                "Monday",
                "Tuesday",
                "Wednesday",
                "Thursday",
                "Friday",
                "Saturday",
                "Sunday",
            ][i]
        });
    let missed = state
        .habits
        .iter()
        .map(|h| {
            let n = (today - 30..today)
                .filter(|&d| {
                    h.is_due_on(d) && !matches!(h.at(d).freq, 2 | 5) && !h.is_completed_today(d)
                })
                .count();
            (n, &h.title)
        })
        .filter(|v| v.0 > 0)
        .max()
        .map_or("None".into(), |(n, t)| format!("{t} ({n})"));
    let mut metrics = vec![
        (
            "Last 7 days",
            rate(0, 7),
            format!("Previous week  {}", rate(7, 7)),
        ),
        (
            "Last 30 days",
            rate(0, 30),
            format!("Previous 30 days  {}", rate(30, 30)),
        ),
        (
            "52-week consistency",
            rate(0, 364),
            "Scheduled habits completed".into(),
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
    let n = values.len() as f64;
    let (mut x, mut y, mut xx, mut yy, mut xy) = (0., 0., 0., 0., 0.);
    for &(a, b) in values {
        x += a;
        y += b;
        xx += a * a;
        yy += b * b;
        xy += a * b
    }
    let denom = ((n * xx - x * x) * (n * yy - y * y)).sqrt();
    (denom > 0.).then(|| (n * xy - x * y) / denom)
}
#[test]
fn correlation_needs_variation() {
    assert_eq!(correlation(&[(2., 50.); 8]), None);
    assert_eq!(
        correlation(&[(1., 0.), (1., 0.), (2., 50.), (2., 50.), (3., 100.)]),
        Some(1.)
    );
}

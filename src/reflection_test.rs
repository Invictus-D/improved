use super::*;
use slint::platform::{
    self,
    software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    WindowAdapter,
};
use std::cell::Cell;

struct TestPlatform(Rc<MinimalSoftwareWindow>, Rc<Cell<u64>>);
impl platform::Platform for TestPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
    fn duration_since_start(&self) -> Duration {
        Duration::from_millis(self.1.get())
    }
}

// Render the real component. Track the green Save button, including the frames between
// gaining focus and receiving the first IME inset and after an Android window resize.
#[test]
fn reflection_keyboard_water_and_navigation() {
    let adapter = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let time = Rc::new(Cell::new(10));
    platform::set_platform(Box::new(TestPlatform(adapter.clone(), time.clone()))).unwrap();
    let ui = MainWindow::new().unwrap();
    ui.set_show_welcome(false);
    ui.set_edit_mood(4);
    let history: Vec<_> = (0..1500)
        .map(|i| NoteHistoryItem {
            date_label: format!("Day {i}").into(),
            note: "Testing a long list of reflections".into(),
            ..Default::default()
        })
        .collect();
    ui.set_note_history(ModelRc::new(VecModel::from(history)));
    ui.set_show_note_modal(true);
    ui.set_note_composer_open(true);
    ui.show().unwrap();
    let render = |height: u32, keyboard: u32| {
        adapter.set_size(slint::PhysicalSize::new(390, height));
        ui.window().set_virtual_keyboard(
            slint::LogicalPosition::new(0., (800 - keyboard) as f32),
            slint::LogicalSize::new(390., keyboard as f32),
            i_slint_core::InternalToken,
        );
        time.set(time.get() + 16);
        platform::update_timers_and_animations();
        let mut pixels = vec![slint::Rgb8Pixel::default(); 390 * height as usize];
        ui.window().request_redraw();
        adapter.draw_if_needed(|r| {
            r.render(&mut pixels, 390);
        });
        pixels.as_chunks::<390>().0.iter().rposition(|row| {
            row.iter()
                .filter(|p| p.g > 165 && p.r < 70 && p.b < 130)
                .count()
                > 200
        })
    };
    render(800, 0);
    time.set(500);
    render(800, 0);
    // Exercise the full-screen JournalView layout across resting and keyboard heights
    let button = platform::PointerEventButton::Left;
    render(800, 330);
    render(800, 0);

    // Select a serving inside the water card and use the progress control to log it.
    ui.set_show_note_modal(false);
    ui.set_habits(ModelRc::new(VecModel::from(vec![HabitItem {
        id: 7,
        title: "Water".into(),
        water: true,
        unit: "ml".into(),
        tap_count: 1000,
        target_count: 2000,
        is_last: true,
        ..Default::default()
    }])));
    use slint::Model;
    let requests = Rc::new(RefCell::new(Vec::new()));
    let records = requests.clone();
    ui.on_toggle_habit(move |id, ml| records.borrow_mut().push((id, ml)));
    let weak = ui.as_weak();
    ui.on_select_water_serving(move |id, serving| {
        let model = weak.unwrap().get_habits();
        let mut habit = model.row_data(0).unwrap();
        assert_eq!(id, habit.id);
        habit.serving_ml = serving;
        model.set_row_data(0, habit);
    });
    render(800, 0);
    time.set(time.get() + 700);
    render(800, 0);
    let mut pixels = vec![slint::Rgb8Pixel::default(); 390 * 800];
    ui.window().request_redraw();
    adapter.draw_if_needed(|r| {
        r.render(&mut pixels, 390);
    });
    let bar = pixels
        .as_chunks::<390>()
        .0
        .iter()
        .position(|row| {
            row.iter()
                .filter(|p| p.r == 34 && p.g == 184 && p.b == 229)
                .count()
                > 60
        })
        .expect("water progress visible");
    let tap = |x, y| {
        let position = slint::LogicalPosition::new(x, y);
        ui.window()
            .dispatch_event(platform::WindowEvent::PointerPressed { position, button });
        ui.window()
            .dispatch_event(platform::WindowEvent::PointerReleased { position, button });
        render(800, 0);
    };
    let card_y = bar as f32 - 26.;
    tap(190., card_y);
    assert!(ui.get_show_water_serving());
    tap(150., 718.);
    assert!(!ui.get_show_water_serving());
    assert!(requests.borrow().is_empty());
    tap(50., card_y);
    tap(50., card_y);
    assert_eq!(*requests.borrow(), [(7, 500), (7, 500)]);
    let model = ui.get_habits();
    let mut completed = model.row_data(0).unwrap();
    completed.completed = true;
    completed.tap_count = completed.target_count;
    model.set_row_data(0, completed);
    tap(50., card_y);
    assert_eq!(requests.borrow().len(), 2);

    // Check actual painted colors. Completion and hydration must not inherit
    // the button accent, including when the water target has been reached.
    let theme = ui.global::<Theme>();
    let palette = [
        [249, 115, 22],
        [56, 189, 248],
        [167, 139, 250],
        [251, 113, 133],
        [245, 158, 11],
        [34, 197, 94],
    ];
    for dark in [false, true] {
        ui.set_manual_dark(dark);
        for (index, expected) in palette.into_iter().enumerate() {
            theme.set_accent_index(index as i32);
            render(800, 0);
            time.set(time.get() + 400);
            render(800, 0);
            ui.window().request_redraw();
            adapter.draw_if_needed(|r| {
                r.render(&mut pixels, 390);
            });
            let rgb = |p: &slint::Rgb8Pixel| [p.r, p.g, p.b];
            assert_eq!(rgb(&pixels[735 * 390 + 345]), expected);
            let rows = pixels.as_chunks::<390>().0;
            assert!(
                rows[bar]
                    .iter()
                    .filter(|p| rgb(p) == [34, 184, 229])
                    .count()
                    > 200
            );
            assert!(rows[bar - 38..bar - 12].iter().any(|row| row[20..65]
                .iter()
                .filter(|p| rgb(p) == [34, 184, 229])
                .count()
                > 10));
            assert!(rows[..bar - 50].iter().any(|row| row[25..55]
                .iter()
                .filter(|p| rgb(p) == [249, 115, 22])
                .count()
                > 5));
        }
    }
    theme.set_accent_index(0);

    let gestures = Rc::new(RefCell::new(Vec::new()));
    let skipped = gestures.clone();
    ui.on_toggle_skip(move |id| skipped.borrow_mut().push((id, "skip")));
    let edited = gestures.clone();
    ui.on_open_edit(move |id| edited.borrow_mut().push((id, "edit")));
    let drag = |from, to, dy| {
        let start = slint::LogicalPosition::new(from, card_y);
        let end = slint::LogicalPosition::new(to, card_y + dy);
        ui.window()
            .dispatch_event(platform::WindowEvent::PointerPressed {
                position: start,
                button,
            });
        ui.window()
            .dispatch_event(platform::WindowEvent::PointerMoved { position: end });
        ui.window()
            .dispatch_event(platform::WindowEvent::PointerReleased {
                position: end,
                button,
            });
        render(800, 0);
    };
    drag(190., 211., 0.);
    assert!(!ui.get_show_water_serving());
    drag(190., 250., 3.);
    drag(247., 181., 0.);
    assert!(!ui.get_show_water_serving());
    assert!(gestures.borrow().is_empty());
    ui.set_show_settings(true);
    render(800, 0);
    for (index, y) in [135., 210., 280., 375., 445.].into_iter().enumerate() {
        tap(162., y);
        assert_eq!(
            ui.get_settings_page(),
            index as i32 + 1,
            "Settings row {}",
            index + 1
        );
        tap(36., 63.);
        assert_eq!(ui.get_settings_page(), 0);
    }
    if let Some(dir) = std::env::var_os("SETTINGS_PREVIEW_DIR") {
        ui.set_show_settings(true);
        ui.set_settings_page(2);
        ui.set_nav_hidden(false);
        for dark in [true, false] {
            ui.set_manual_dark(dark);
            render(800, 0);
            time.set(time.get() + 400);
            render(800, 0);
            let mut frame = vec![slint::Rgb8Pixel::default(); 390 * 800];
            ui.window().request_redraw();
            adapter.draw_if_needed(|r| {
                r.render(&mut frame, 390);
            });
            let mut bytes = b"P6\n390 800\n255\n".to_vec();
            for pixel in &frame {
                bytes.extend([pixel.r, pixel.g, pixel.b]);
            }
            std::fs::write(
                PathBuf::from(&dir).join(format!("settings-icons-{dark}.ppm")),
                bytes,
            )
            .unwrap();
        }
        ui.set_settings_page(0);
    }
    ui.set_show_settings(false);
    ui.set_show_stats(true);
    ui.set_period_rate(75);
    ui.set_period_delta_label("+8% vs prev".into());
    ui.set_period_delta_dir(1);
    ui.set_period_summary_label("6/8 due".into());
    ui.set_total_checkins(6);
    ui.set_category_stats(ModelRc::new(VecModel::from(vec![CategoryStatItem {
        category: 0,
        label: "HEALTH".into(),
        done_count: 6,
        due_count: 8,
        rate: 75,
    }])));
    ui.set_activity_grid(ModelRc::new(VecModel::from(vec![50; 364])));
    ui.set_weekly_bars(ModelRc::new(VecModel::from(vec![
        DailyBarItem {
            percent: 0,
            due_count: 2,
            level: 4,
            label: "M".into(),
            date_str: "2026-12-14".into(),
            ..Default::default()
        };
        7
    ])));
    ui.set_mood_bars(ModelRc::new(VecModel::from(vec![
        MoodBarItem {
            mood: 0,
            label: "M".into(),
            date_str: "Mon, 14 Dec".into(),
            ..Default::default()
        };
        7
    ])));
    ui.set_mood_counts(ModelRc::new(VecModel::from(vec![1, 1, 2, 3])));
    ui.set_mood_total(7);
    let preview_accent = std::env::var("PREVIEW_ACCENT")
        .ok()
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(0)
        .clamp(0, 5);
    theme.set_accent_index(preview_accent);
    if let Some(dir) = std::env::var_os("STATS_PREVIEW_DIR") {
        ui.set_show_stats(true);
        ui.set_show_settings(false);
        ui.set_show_note_modal(false);
        ui.set_nav_hidden(false);
        ui.set_active_days(286);
        ui.set_review_summary("2 / 3 prompts completed · Dec 14–20".into());
        ui.set_activity_grid(ModelRc::new(VecModel::from(
            (0..364)
                .map(|i| {
                    if (i * 17) % 14 < 3 {
                        -1
                    } else {
                        25 + (i * 29) % 76
                    }
                })
                .collect::<Vec<_>>(),
        )));
        ui.set_current_streak(12);
        ui.set_total_checkins(184);
        ui.set_period_rate(78);
        ui.set_period_delta_label("+8% vs prev".into());
        ui.set_period_delta_dir(1);
        ui.set_period_summary_label("Best · Tue 100%".into());
        ui.set_avg_mood_label("Avg · Good".into());
        ui.set_calendar_month_label("December 2026".into());
        ui.set_month_rate(81);
        ui.set_selected_day_label("Fri, 18 Dec  ·  6/7 done".into());
        ui.set_selected_cal_date("2026-12-18".into());
        ui.set_weekly_bars(ModelRc::new(VecModel::from(
            [
                ("M", 72),
                ("T", 100),
                ("W", 62),
                ("T", 78),
                ("F", 86),
                ("S", 68),
                ("S", 82),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (label, percent))| DailyBarItem {
                label: label.into(),
                percent,
                due_count: 8,
                done_count: percent * 8 / 100,
                level: if percent >= 80 { 3 } else { 2 },
                is_today: i == 6,
                ..Default::default()
            })
            .collect::<Vec<_>>(),
        )));
        ui.set_category_stats(ModelRc::new(VecModel::from(vec![
            CategoryStatItem {
                category: 0,
                label: "Health".into(),
                done_count: 7,
                due_count: 8,
                rate: 88,
            },
            CategoryStatItem {
                category: 1,
                label: "Study".into(),
                done_count: 6,
                due_count: 8,
                rate: 74,
            },
            CategoryStatItem {
                category: 3,
                label: "Mind".into(),
                done_count: 5,
                due_count: 8,
                rate: 62,
            },
        ])));
        ui.set_mood_bars(ModelRc::new(VecModel::from(
            [
                ("M", 3),
                ("T", 4),
                ("W", 2),
                ("T", 1),
                ("F", 3),
                ("S", 4),
                ("S", 4),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (label, mood))| MoodBarItem {
                label: label.into(),
                mood,
                percent: mood * 25,
                is_today: i == 6,
                ..Default::default()
            })
            .collect::<Vec<_>>(),
        )));
        let mut hm = Vec::new();
        for i in 0..32 {
            let day = i;
            hm.push(HeatmapCell {
                level: if day == 0 {
                    0
                } else if day == 9 {
                    4
                } else if day > 22 {
                    0
                } else if day % 5 == 0 {
                    2
                } else {
                    3
                },
                day_num: if day == 0 {
                    "".into()
                } else {
                    day.to_string().into()
                },
                date_str: if day == 0 {
                    "".into()
                } else {
                    format!("2026-12-{day:02}").into()
                },
                in_month: day > 0 && day <= 31,
                is_today: day == 22,
                ..Default::default()
            });
        }
        ui.set_heatmap(ModelRc::new(VecModel::from(hm)));
        ui.set_cal_day_habits(ModelRc::new(VecModel::from(vec![
            DayHabitDetail {
                id: 1,
                title: "Morning walk".into(),
                completed: true,
                status: "Done".into(),
                ..Default::default()
            },
            DayHabitDetail {
                id: 2,
                title: "Read 30 minutes".into(),
                completed: true,
                status: "Done".into(),
                ..Default::default()
            },
            DayHabitDetail {
                id: 3,
                title: "Evening stretch".into(),
                completed: false,
                status: "Missed".into(),
                ..Default::default()
            },
        ])));
        let snap = |name: &str, dark: bool| {
            ui.set_manual_dark(dark);
            render(800, 0);
            time.set(time.get() + 400);
            render(800, 0);
            let mut frame = vec![slint::Rgb8Pixel::default(); 390 * 800];
            ui.window().request_redraw();
            adapter.draw_if_needed(|r| {
                r.render(&mut frame, 390);
            });
            let mut bytes = b"P6\n390 800\n255\n".to_vec();
            for p in &frame {
                bytes.extend([p.r, p.g, p.b]);
            }
            std::fs::write(PathBuf::from(&dir).join(name), bytes).unwrap();
        };
        tap(75., 114.);
        snap("stats-ui-overview-dark.ppm", true);
        snap("stats-ui-overview-light.ppm", false);
        tap(195., 114.);
        snap("stats-ui-month-dark.ppm", true);
        tap(315., 114.);
        snap("stats-ui-trends-light.ppm", false);
        snap("stats-ui-trends-dark.ppm", true);
    }
    if let Some(dir) = std::env::var_os("MOOD_PREVIEW_DIR") {
        let sample = [
            ("Mon", 3, "Good", "2026-12-14", ""),
            ("Tue", 4, "Great", "2026-12-15", "Solid morning routine"),
            ("Wed", 2, "Okay", "2026-12-16", "Busy day"),
            ("Thu", 1, "Low", "2026-12-17", "Tired"),
            (
                "Fri",
                3,
                "Good",
                "2026-12-18",
                "Evening walk felt refreshing",
            ),
            ("Sat", 4, "Great", "2026-12-19", ""),
            ("Sun", 4, "Great", "2026-12-20", ""),
        ];
        ui.set_avg_mood_label("Avg · Good".into());
        ui.set_mood_bars(ModelRc::new(VecModel::from(
            sample
                .into_iter()
                .enumerate()
                .map(
                    |(i, (label, mood, mood_label, date_str, note))| MoodBarItem {
                        label: label.into(),
                        date_str: date_str.into(),
                        mood,
                        percent: mood * 25,
                        mood_label: mood_label.into(),
                        note: note.into(),
                        is_today: i == 6,
                    },
                )
                .collect::<Vec<_>>(),
        )));
        if std::env::var_os("STATS_PREVIEW_DIR").is_none() {
            tap(315., 114.);
            render(800, 0);
        }
        tap(315., 114.);
        ui.set_selected_mood_label("2026-12-18  ·  Good  ·  Evening walk felt refreshing".into());
        for dark in [true, false] {
            ui.set_manual_dark(dark);
            render(800, 0);
            time.set(time.get() + 400);
            render(800, 0);
            let mut frame = vec![slint::Rgb8Pixel::default(); 390 * 800];
            ui.window().request_redraw();
            adapter.draw_if_needed(|r| {
                r.render(&mut frame, 390);
            });
            let mut bytes = b"P6\n390 800\n255\n".to_vec();
            for pixel in &frame {
                bytes.extend([pixel.r, pixel.g, pixel.b]);
            }
            std::fs::write(
                PathBuf::from(&dir).join(format!("mood-ui-{dark}.ppm")),
                bytes,
            )
            .unwrap();
        }
    }
    ui.set_calendar_is_current_month(false);
    ui.set_heatmap(ModelRc::new(VecModel::from(vec![
        HeatmapCell::default();
        42
    ])));
    ui.set_habit_stats(ModelRc::new(VecModel::from(vec![
        HabitStatItem {
            id: 1,
            title: "Walk".into(),
            rate: 80,
            streak: 4,
            ratio_label: "4/5".into(),
            ..Default::default()
        };
        10
    ])));
    render(800, 0);
    // Tap Calendar, Insights, then back to Overview across the 3-segment header.
    for x in [195., 315., 75.] {
        tap(x, 114.);
    }

    // Journal filters must reach the Rust model rather than only changing icon colors.
    ui.set_show_stats(false);
    ui.set_show_settings(false);
    ui.set_show_note_modal(true);
    let searches = Rc::new(Cell::new(0));
    let events = searches.clone();
    ui.on_search_notes(move || events.set(events.get() + 1));
    render(800, 0);
    tap(306., 73.);
    assert!(ui.get_pinned_only());
    tap(306., 73.);
    assert!(!ui.get_pinned_only());
    ui.set_note_query("walk".into());
    render(800, 0);
    assert!(searches.get() >= 3);
    ui.set_note_query("".into());
    ui.set_show_note_modal(false);
    theme.set_accent_index(0);
    // Exercise the four destinations inside the split pill and the detached Add FAB.
    let reflected = Rc::new(Cell::new(false));
    let opened = reflected.clone();
    ui.on_open_note_sheet(move || opened.set(true));
    ui.set_daily_mood(4);
    ui.set_nav_hidden(false);
    render(800, 0);
    time.set(time.get() + 400);
    render(800, 0);
    tap(55., 750.);
    assert!(!ui.get_show_stats() && !ui.get_show_settings());
    tap(124., 750.);
    assert!(reflected.get());
    tap(194., 750.);
    assert!(ui.get_show_stats());
    tap(263., 750.);
    assert!(ui.get_show_settings() && !ui.get_show_stats());
    for dark in [true, false] {
        ui.set_manual_dark(dark);
        render(800, 0);
        time.set(time.get() + 400);
        render(800, 0);
        let mut frame = vec![slint::Rgb8Pixel::default(); 390 * 800];
        ui.window().request_redraw();
        adapter.draw_if_needed(|r| {
            r.render(&mut frame, 390);
        });
        if let Some(dir) = std::env::var_os("NAV_PREVIEW_DIR") {
            let mut bytes = b"P6\n390 118\n255\n".to_vec();
            for pixel in &frame[682 * 390..] {
                bytes.extend([pixel.r, pixel.g, pixel.b]);
            }
            std::fs::write(
                PathBuf::from(dir).join(format!("navigation-{dark}.ppm")),
                bytes,
            )
            .unwrap();
        }
        let surface = frame[750 * 390 + 32];
        assert_eq!(surface.r < 128, dark);
        let add = frame[735 * 390 + 345];
        assert!(add.r > add.g && add.g > add.b);
    }
    tap(345., 750.);
    assert!(ui.get_show_add());
    ui.set_show_add(false);
    ui.set_habit_tool(4);
    ui.set_review_edited(true);
    ui.set_review_worked("Two walks\nOne study session".into());
    let saves = Rc::new(Cell::new(0));
    let saved = saves.clone();
    ui.on_save_weekly_review(move || saved.set(saved.get() + 1));
    render(800, 330);
    let position = slint::LogicalPosition::new(60., 449.);
    ui.window()
        .dispatch_event(platform::WindowEvent::PointerPressed { position, button });
    ui.window()
        .dispatch_event(platform::WindowEvent::PointerReleased { position, button });
    assert_eq!(saves.get(), 1);
    assert_eq!(ui.get_habit_tool(), 4);
    theme.set_accent_index(preview_accent);
    if let Some(dir) = std::env::var_os("JOURNAL_PREVIEW_DIR") {
        ui.set_habit_tool(0);
        ui.set_show_stats(false);
        ui.set_show_settings(false);
        ui.set_show_note_modal(true);
        ui.set_nav_hidden(false);
        ui.set_edit_mood(3);
        ui.set_journal_count(14);
        ui.set_journal_today("2026-12-22".into());
        ui.set_journal_selected("2026-12-22".into());
        ui.set_journal_month("December 2026".into());
        ui.set_journal_week(ModelRc::new(VecModel::from(
            [3, 1, 4, 2, 4, 3, 3]
                .into_iter()
                .enumerate()
                .map(|(i, mood)| JournalDay {
                    date: format!("2026-12-{}", 16 + i).into(),
                    number: (16 + i).to_string().into(),
                    letter: ["M", "T", "W", "T", "F", "S", "S"][i].into(),
                    mood,
                })
                .collect::<Vec<_>>(),
        )));
        ui.set_note_edit_date_label("TODAY".into());
        ui.set_prompt("What gave you energy today?".into());
        ui.set_edit_note_text(
            "Finished my morning walk before work and read 20 pages without checking my phone."
                .into(),
        );
        ui.set_note_history(ModelRc::new(VecModel::from(vec![
            NoteHistoryItem {
                pinned: true,
                day_str: "2026-12-22".into(),
                date_label: "22 Dec".into(),
                mood: 3,
                mood_label: "Good".into(),
                note: "Finished my morning walk before work and read 20 pages.".into(),
                is_selected: true,
            },
            NoteHistoryItem {
                pinned: true,
                day_str: "2026-12-21".into(),
                date_label: "21 Dec".into(),
                mood: 4,
                mood_label: "Great".into(),
                note: "Solid Sunday reset. Meal prepped & hit water goal.".into(),
                is_selected: false,
            },
            NoteHistoryItem {
                pinned: false,
                day_str: "2026-12-20".into(),
                date_label: "20 Dec".into(),
                mood: 2,
                mood_label: "Okay".into(),
                note: "Low sleep last night, kept streak alive with a walk.".into(),
                is_selected: false,
            },
            NoteHistoryItem {
                pinned: false,
                day_str: "2026-12-19".into(),
                date_label: "19 Dec".into(),
                mood: 1,
                mood_label: "Low".into(),
                note: "Tough day, resting early.".into(),
                is_selected: false,
            },
        ])));
        for dark in [true, false] {
            ui.set_manual_dark(dark);
            render(800, 0);
            time.set(time.get() + 400);
            render(800, 0);
            let mut frame = vec![slint::Rgb8Pixel::default(); 390 * 800];
            ui.window().request_redraw();
            adapter.draw_if_needed(|r| {
                r.render(&mut frame, 390);
            });
            let mut bytes = b"P6\n390 800\n255\n".to_vec();
            for pixel in &frame {
                bytes.extend([pixel.r, pixel.g, pixel.b]);
            }
            std::fs::write(
                PathBuf::from(&dir).join(format!("journal-ui-{dark}.ppm")),
                bytes,
            )
            .unwrap();
        }
    }
    if let Some(dir) = std::env::var_os("TODAY_PREVIEW_DIR") {
        ui.set_habit_tool(0);
        ui.set_show_stats(false);
        ui.set_show_settings(false);
        ui.set_show_note_modal(false);
        ui.set_nav_hidden(false);
        ui.set_today_date("TUESDAY · 22 DEC".into());
        ui.set_greeting("Good evening".into());
        ui.set_is_viewing_today(true);
        ui.set_user_name("Deepak".into());
        ui.set_selected_date_sub("Good evening, Deepak".into());
        ui.set_selected_done_count(6);
        ui.set_selected_total(8);
        ui.set_current_streak(12);
        ui.set_daily_mood(3);
        let wd_sample = [
            ("M", "14", false, false, true, true),
            ("T", "15", false, false, true, true),
            ("W", "16", false, false, true, true),
            ("T", "17", false, false, true, false),
            ("F", "18", false, false, true, true),
            ("S", "19", false, false, true, true),
            ("S", "22", true, true, true, false),
        ];
        ui.set_week_days(ModelRc::new(VecModel::from(
            wd_sample
                .into_iter()
                .enumerate()
                .map(
                    |(i, (letter, day_num, is_today, is_selected, has_done, all_done))| {
                        WeekDayItem {
                            day_offset: i as i32 - 6,
                            letter: letter.into(),
                            day_num: day_num.into(),
                            is_today,
                            is_selected,
                            has_done,
                            all_done,
                        }
                    },
                )
                .collect::<Vec<_>>(),
        )));
        ui.set_week_scroll_index(0);
        ui.set_habits(ModelRc::new(VecModel::from(vec![
            HabitItem {
                id: 1,
                color_id: 12,
                title: "Morning walk".into(),
                group_header: "EVENING".into(),
                completed: true,
                category_label: "30 min".into(),
                time_label: "6:30 AM".into(),
                target_count: 1,
                tap_count: 1,
                streak: 12,
                ..Default::default()
            },
            HabitItem {
                id: 2,
                color_id: 10,
                title: "Read 30 minutes".into(),
                completed: false,
                category_label: "Study".into(),
                time_label: "8:30 PM".into(),
                target_count: 1,
                tap_count: 0,
                streak: 5,
                ..Default::default()
            },
            HabitItem {
                id: 3,
                color_id: 1,
                title: "Drink 3L water".into(),
                water: true,
                serving_ml: 250,
                completed: false,
                category_label: "Health".into(),
                time_label: "9:00 PM".into(),
                target_count: 3000,
                tap_count: 1750,
                ..Default::default()
            },
            HabitItem {
                id: 4,
                color_id: 5,
                title: "Evening stretch".into(),
                completed: false,
                category_label: "Health".into(),
                time_label: "9:30 PM".into(),
                target_count: 1,
                tap_count: 0,
                is_last: true,
                ..Default::default()
            },
        ])));
        for dark in [true, false] {
            ui.set_manual_dark(dark);
            render(800, 0);
            time.set(time.get() + 400);
            render(800, 0);
            let mut frame = vec![slint::Rgb8Pixel::default(); 390 * 800];
            ui.window().request_redraw();
            adapter.draw_if_needed(|r| {
                r.render(&mut frame, 390);
            });
            let mut bytes = b"P6\n390 800\n255\n".to_vec();
            for pixel in &frame {
                bytes.extend([pixel.r, pixel.g, pixel.b]);
            }
            std::fs::write(
                PathBuf::from(&dir).join(format!("today-ui-{dark}.ppm")),
                bytes,
            )
            .unwrap();
        }
    }
    if let Some(dir) = std::env::var_os("WEEKLY_PREVIEW_DIR") {
        ui.set_show_note_modal(false);
        ui.set_show_stats(false);
        ui.set_show_settings(true);
        ui.set_settings_page(0);
        ui.set_habit_tool(4);
        ui.set_tool_title("Dec 14 – Dec 20".into());
        ui.set_tool_hint("This week · Mon–Sun".into());
        ui.set_review_worked("Hit 5 morning walks and kept reading daily.".into());
        ui.set_review_difficult("".into());
        ui.set_review_next("Sleep before 11 PM on weekdays.".into());
        ui.set_review_can_advance(false);
        for dark in [true, false] {
            ui.set_manual_dark(dark);
            render(800, 0);
            time.set(time.get() + 400);
            render(800, 0);
            let mut frame = vec![slint::Rgb8Pixel::default(); 390 * 800];
            ui.window().request_redraw();
            adapter.draw_if_needed(|r| {
                r.render(&mut frame, 390);
            });
            let mut bytes = b"P6\n390 800\n255\n".to_vec();
            for pixel in &frame {
                bytes.extend([pixel.r, pixel.g, pixel.b]);
            }
            std::fs::write(
                PathBuf::from(&dir).join(format!("weekly-ui-{dark}.ppm")),
                bytes,
            )
            .unwrap();
        }
    }
    // The detail sheet should keep the calendar and edit action together on
    // tall phones, independently of the selected habit and app colors.
    ui.set_show_settings(false);
    ui.set_show_stats(false);
    ui.set_show_note_modal(false);
    ui.set_habit_tool(0);
    ui.set_info_habit_id(7);
    ui.set_info_title("Morning walk".into());
    ui.set_info_subtitle("Health · Daily · 6:30 AM".into());
    ui.set_info_streak(4);
    ui.set_info_best_streak(9);
    ui.set_info_rate_30(75);
    ui.set_info_total(82);
    ui.set_info_freeze_on(true);
    let today = days_from_civil(2026, 12, 23);
    let mut habit = seed_habits(today - 26).remove(0);
    for offset in 1..=26 {
        if offset == 7 {
            habit.skipped.insert(today - offset);
        } else if offset % 5 != 0 {
            habit.progress.insert(today - offset, 1);
        }
    }
    ui.set_info_days(ModelRc::new(VecModel::from(habit_info_days(&habit, today))));
    ui.set_show_habit_info(true);
    let mut edit_y = 0;
    for (height, dark, color) in [(960, true, 5), (800, false, 2), (800, true, 1)] {
        theme.set_accent_index(2);
        ui.set_info_color_id(color);
        ui.set_manual_dark(dark);
        render(height, 0);
        time.set(time.get() + 500);
        render(height, 0);
        let mut frame = vec![slint::Rgb8Pixel::default(); 390 * height as usize];
        ui.window().request_redraw();
        adapter.draw_if_needed(|r| {
            r.render(&mut frame, 390);
        });
        if let Some(dir) = std::env::var_os("INFO_PREVIEW_DIR") {
            let mut bytes = format!("P6\n390 {height}\n255\n").into_bytes();
            for p in &frame {
                bytes.extend([p.r, p.g, p.b]);
            }
            std::fs::write(
                PathBuf::from(dir).join(format!("insights-{height}-{dark}.ppm")),
                bytes,
            )
            .unwrap();
        }
        let rows = frame.as_chunks::<390>().0;
        let top = rows
            .iter()
            .position(|row| {
                row.iter()
                    .filter(|p| [p.r, p.g, p.b] == [167, 139, 250])
                    .count()
                    > 250
            })
            .expect("Edit habit action visible");
        let legend = rows[..top]
            .iter()
            .rposition(|row| row.iter().any(|p| [p.r, p.g, p.b] == [239, 68, 68]))
            .expect("Missed legend visible");
        assert!(
            (6..=18).contains(&(top - legend)),
            "legend gap {}",
            top - legend
        );
        edit_y = top + 20;
    }
    tap(195., edit_y as f32);
    assert!(!ui.get_show_habit_info());
    assert_eq!(gestures.borrow().last(), Some(&(7, "edit")));
    check_journal_and_stats_models(&ui);

    ui.set_goal_count("350".into());
    assert_eq!(read_goal_count(&ui), Some(350));
    ui.set_goal_count("0".into());
    assert_eq!(read_goal_count(&ui), None);
    ui.set_goal_count("2.5".into());
    assert_eq!(read_goal_count(&ui), None);
}

// Run on the existing Slint test platform. No persistent storage or device data.
fn check_journal_and_stats_models(ui: &MainWindow) {
    use slint::Model;
    let today = days_from_civil(2026, 12, 22);
    let mut habits = seed_habits(today - 6);
    habits.truncate(1);
    habits[0].progress.extend([(today - 1, 1), (today, 1)]);
    let mut state = AppState {
        habits,
        next_id: 2,
        active_filter: 0,
        category_filter: -1,
        search_query: String::new(),
        streak_cache: BTreeMap::new(),
        dark_mode: true,
        group_by_slot: true,
        graph_days: 7,
        selected_day: today,
        last_today: today,
        selected_cal_day: today,
        note_edit_day: today,
        cal_year: 2026,
        cal_month: 12,
        last_deleted: vec![],
        stats_dirty: true,
        daily_notes: BTreeMap::from([
            (today - 30, (2, "November".into())),
            (today - 1, (4, "Walked outside".into())),
            (today, (3, "Read".into())),
        ]),
        haptics_enabled: false,
        reminders_enabled: false,
        water_reminders_enabled: false,
        onboarding_done: true,
        extra: ExtraPrefs::default(),
        note_undo: None,
        range: None,
        last_backup_label: String::new(),
        revision: 0,
        restore: 0,
        blocked: false,
        unsaved: false,
        new_days_mask: 127,
        edit_days_mask: 127,
        save_path: None,
        toast_timer: None,
        milestone_timer: None,
        checkin_undo: None,
        checkin_undo_timer: None,
        input_error_timer: None,
        #[cfg(target_os = "android")]
        android_app: None,
    };
    state.extra.options.pins.insert(today - 1);
    state
        .extra
        .options
        .weekly_reviews
        .insert(today - 1, ["Walk".into(), String::new(), "Read".into()]);
    ui.set_pinned_only(true);
    ui.set_note_query("WALK".into());
    sync_reflections(ui, &state);
    assert_eq!(ui.get_journal_count(), 2);
    assert_eq!(ui.get_note_history().row_count(), 1);
    assert_eq!(ui.get_note_history().row_data(0).unwrap().mood, 4);
    assert_eq!(ui.get_journal_week().row_count(), 7);
    // The journal strip is anchored to the device date, not the fixture date.
    let selected = ui.get_journal_selected();
    let entry = ui
        .get_journal_week()
        .iter()
        .find(|day| day.date == selected)
        .expect("the selected date must be in the visible week");
    assert_eq!(entry.mood, 3);
    ui.set_show_stats(false);
    stats::refresh(ui, &mut state, today, today);
    assert_eq!(ui.get_current_streak(), 2);
    assert!(state.stats_dirty);
    ui.set_show_stats(true);
    stats::refresh(ui, &mut state, today, today);
    assert_eq!(ui.get_activity_grid().row_count(), 364);
    assert_eq!(ui.get_activity_grid().row_data(356), Some(-1));
    assert_eq!(ui.get_activity_grid().row_data(361), Some(0));
    assert_eq!(ui.get_activity_grid().row_data(362), Some(100));
    assert_eq!(ui.get_activity_grid().row_data(363), Some(100));
    assert_eq!(ui.get_active_days(), 2);
    assert_eq!(ui.get_period_rate(), 29);
    assert_eq!(ui.get_mood_total(), 2);
    assert_eq!(
        ui.get_review_summary().as_str(),
        "2 / 3 prompts completed · Dec 21–27"
    );
    assert_eq!(ui.get_cal_day_habits().row_count(), 1);
    assert!(ui.get_cal_day_habits().row_data(0).unwrap().completed);

    // Exercise both sides of the wrap and exclude the day before the window.
    state.habits[0].created = today - 364;
    state.habits[0].progress.clear();
    for offset in [-1, 0, 181, 182, 363] {
        state.habits[0].progress.insert(today - 363 + offset, 1);
    }
    for sunday_first in [true, false] {
        state.extra.week_start_sun = sunday_first;
        state.stats_dirty = true;
        stats::refresh(ui, &mut state, today, today);
        let grid = ui.get_activity_grid();
        assert_eq!(grid.row_count(), 364);
        assert_eq!(ui.get_active_days(), 4);
        for index in 0..364 {
            let expected = if matches!(index, 0 | 181 | 182 | 363) {
                100
            } else {
                0
            };
            assert_eq!(grid.row_data(index), Some(expected), "day {index}");
        }
    }
}

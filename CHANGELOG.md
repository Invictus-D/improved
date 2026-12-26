# Changelog

## Unreleased (revamped)

### Added

- **Dynamic App Icon Picker** (`Settings → Appearance → App icon`) with 4 icons (**Sunset**, **Emerald**, **Indigo**, **Daylight**), auto-synced accent colors, Android `<activity-alias>` switcher, and backward-compatible `#ICON` TSV record.
- **Today Hero Ring & Glance Strip:** Enlarged `84px` Hero Progress Ring and quick 2-pill glance strip (`streak` + `mood`) on the Today screen.
- **Weekly Review Progress Pill:** Live `x / 3` completion pill across the three reflection prompts.
- **Exact Alarm Timing, Test Reminder & Themed Permission Modals:** Added `Exact alarm timing` and `Test reminder` entries in Notification settings, plus themed in-app bottom sheets for exact-alarm permission, app lock, vibration duration, backup restore, and restore default habits.
- **Check-in Undo Pill & Header Reorder Arrows:** Added a 3.5-second floating Undo pill on Today check-ins and compact `↑` / `↓` reorder arrow buttons in the habit info sheet header.
- **First-Time Quick Setup & Animated Logo Splash:** Replaced the static onboarding/splash screen with an animated active app logo reveal (`260ms` fade + scale) and an interactive Quick Setup card (optional name, theme selector, and daily reminders toggle).
- **App Logo & README:** Added the Sunset Streak app logo, redesigned `README.md`, and credited Slint UI.

### Changed

- **Today / Homepage (Option 1 Bento Accent Habit Cards & Water Card):** Full-width habit cards with left-side habit-colored accent strip, circular check-in rings, right-side streak pill badge (`Nd`), multi-step progress bar for all multi-target habits, and a redesigned cyan-tinted Water card with droplet/percentage ring and quick `+250ml` pill. Cleaner default view without search/filter clutter or the timeline red now-line.
- **Slim Split-Pill Bottom Navbar:** Redesigned into a compact `50px` floating capsule pill (icon-only active highlight, crisp labels) paired with a detached circular `+` FAB.
- **Stats Bento Analytics Studio (`Overview`, `Month`, `Trends`):**
  - **Overview:** Enlarged hero ring (`116px`/`128px`) and taller Completion area/line chart (`144px`) to fill card space cleanly.
  - **Month:** Auto-selects today's date on open/month change, renders completed habit dots in each habit's own color, and uses a darker, higher-contrast red for `"Missed"` status text.
  - **Trends:** Shows all 52 weeks in the activity heatmap, Mood Flow line with colored nodes and `Avg` pill, and compact habit insights.
- **Journal & Weekly Review:** Full-screen Journal view with glowing Mood Halo orb + 4-pill mood selector; Weekly Review redesigned into 3 color-coded prompt cards (**WINS**, **FRICTION**, **NEXT WEEK**).
- **Default Accent & Independent App Icon:** Set default accent to **Sunset Orange (`#f97316`)**, boosted palette vibrancy, and decoupled launcher icon selection from the app accent color.
- **Milestone Toast & In-App Sheets:** Redesigned streak/completion celebration toast with Sunset/Amber gradient at the top of the screen, and replaced system Android `AlertDialog` popups (backup restore, app lock, vibration duration) with themed in-app bottom sheets.
- **Exact-Alarm Reminders Default On:** Enabled exact-alarm reminder scheduling by default for habit-time notifications.

### Fixed

- **Android Exact-Alarm & Permission Flow:** Properly cancelled `PendingIntent`s in `ReminderScheduler.cancelByReqCode`, cancelled `REQ_DAILY_SUMMARY` when summary is disabled, guarded `maybeRequestExactAlarm` / `permissionPromptRunnable` with `locked(this)`, and wired `openExactAlarmSettings()` safely.
- **Habit Info Sheet Title:** Fixed `...` elision so the full habit name displays cleanly in `info-sheet`.
- **Dynamic Icon Launch Crash:** Added `android.app.lib_name` metadata to all `<activity-alias>` entries, qualified `slint::android::AndroidApp`, and switched aliases safely on a background thread.

## 1.1.2 beta

### Changed

- Redesigned Stats into three tabs (`Overview`, `Calendar`, `Insights`) with quota-aware totals, balanced bucket ranges, and category/mood breakdowns.
- Replaced the Completion bar chart with an animated area + line chart featuring draw-in reveal, Y-axis guides, color-coded point markers, thinned X-axis labels, and accessible tap targets.
- Converted Weekly Review into a compact half-page bottom sheet with a fixed week stepper, clean close/discard header, and pinned pill Save button.

### Fixed

- Removed the blank vertical gap between the `LAST 30 DAYS` heading and the mini calendar grid in the habit info sheet.
- Hardened Rust core reliability: JNI exception/ref handling, removed `WaterPlan` panics, strict ASCII digit time parsing, serialized background saves, tighter ID/target validation, restore rollback, and race guards.
- Hardened Android integration: null-safe widget/receiver/backup handling, rescheduling on time and timezone changes, cleanup of lingering water alarms, `FLAG_SECURE` on the lock curtain, import dismiss deadlock fix, and safer signing properties parsing in `build-apk.sh`.
- Fixed UI polish and accessibility issues: dark/light contrast, safe-area insets, keyboard handling, Journal focus persistence and tag submission, Welcome tap-blocking/scroll, confirm countdown race, nested `ScrollView`, and accessibility labels.

## 1.1 beta

### Added

- Log water from Today with a saved serving size and daily goal. Set up custom water reminder times or intervals with a wake and sleep window.
- Correct past check-ins from the Stats calendar and schedule target changes without changing which goal applied on earlier dates.
- Move the next habit reminder for today and return to the usual schedule tomorrow.
- Write a weekly review, browse earlier weeks, and save work before switching weeks.
- Add an Android home-screen check-in widget and optional device-authenticated app lock.

### Changed

- Redesigned the navigation bar, Settings, and Stats. Journal has a dedicated navigation tab. Trends uses fixed heatmap colors for completion, missed days, and no data.
- Simplified add and edit forms with a numeric daily goal. Moved skip and delete to explicit controls in Edit Habit.
- Added backup support for planned targets, weekly reviews, and water settings. Earlier backup versions remain readable.

### Fixed

- Water logging stops at the daily goal. The progress ring ignores additional taps once the goal is reached.
- Weekly Review stays usable with the keyboard open, supports multiline answers, and warns before discarding changes.
- Improved Journal keyboard behavior and reminder handling around local midnight and quiet hours.

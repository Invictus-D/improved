# Changelog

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

# Improved Android code review

> Historical review of the original code. Line numbers and verification results below predate the fixes. See the README for current behavior and ANDROID_CHECKS.md for remaining device validation.

The first release priority is preserving the last good copy of user data. File references below use the original line numbers. Java paths are relative to `android/src/com/app/improved/`. Findings come from static review except where marked as reproduced. No device testing was performed.

## High priority

| Finding | Evidence and suggested fix |
|---|---|
| Import can replace all habits with an incomplete file | `MainActivity.java:199–240` accepts a file containing only `#DARK\t1`, or an unrelated eight-column row. Rust silently skips invalid records at `src/lib.rs:1147–1207`. Parse the entire candidate with the Rust loader in strict mode, validate IDs, dates, targets and references, show a restore summary, and keep the previous file until reopening succeeds. Support deliberately empty backups explicitly. |
| Notification progress can disappear | Java rewrites the full file in `ReminderActionReceiver.java:90–185`. Rust checks modification time in only a few callbacks at `src/lib.rs:925,2383,2501,2545,3026`. Mark Done from a notification, then toggle a setting in the open app. The stale snapshot can overwrite the check-in. Serialize all mutations through a single writer, including imports. Reload on resume as well. |
| Failed saves can destroy the good copy | `src/lib.rs:885–904,962–965` retries directly on the live path after a temporary write or rename fails. Low storage can leave a truncated file. The UI receives no error. Both Java writers have similar fallbacks. Keep the old file, return a save result, and offer retry. Distinguish read failure from first launch in `load_state`. |
| Notification completion can leave a habit both skipped and done | `ReminderActionReceiver.java:158–168` treats field 7 as skipped dates. It actually holds the custom time. Rust writes skips separately at `src/lib.rs:861–869`. Complete a skipped habit via notification and its skip survives. Use the same operation as `src/lib.rs:3041` and test that time survives and the skip is removed. |
| Reminder state diverges after import and while disabled | `src/lib.rs:2222–2236,2318–2326,2788,3156,3366,3670` syncs flags but misses individual alarms in these paths. `ReminderScheduler.java:182–225` restores old preference entries. Old titles can still fire and new alarms can be absent. Reconcile the full alarm list from saved habits after restore, startup, and re-enable. Cancel obsolete notifications and snoozes too. |
| Automatic copies contain private notes | `MainActivity.java:44–101` copies the entire TSV into Downloads on Android 10+ on eligible launches. `ui/about_modals.slint:92,104` promises private app storage and also mentions Downloads. Clearing history leaves these copies. Explain this before the first copy, offer opt-in and retention controls, and distinguish app-specific storage on older devices. |

## Progress and statistics

| Finding | Evidence and suggested fix |
|---|---|
| Today and the calendar disagree | `src/lib.rs:1546–1556,1661,1702,2108–2124,2461` counts all habits in Today and sharing but only due ones in calendar calculations. One completed daily habit plus one weekday habit on Sunday gives 50% versus 100%. Use one due-day calculation for the gauge, pending filter, share text, and calendar. Keep the inventory count separate. |
| A successful three-times-weekly goal scores 43% | Reproduced with Monday, Wednesday and Friday completions. `src/lib.rs:50–58,67–69,1834–1852` recognizes the weekly quota only for streaks. Show weekly goal attainment separately from daily activity and use a consistent week boundary. |
| Freeze disappears until the next check-in | Reproduced at `src/lib.rs:72–100`. Complete Monday, miss Tuesday, check Wednesday morning. Streak shows zero with freeze enabled, then jumps to two after completing Wednesday. Apply freeze logic before rejecting yesterday. |
| Long streaks and All time are capped | Reproduced 400 daily completions yielding 365 at `src/lib.rs:84`. At lines 1727–1736 and 1826, All time uses at most 365 days for rates and 30 for graph bars. Aggregate long histories into weeks or months, and track streaks back to the earliest relevant record. |
| New habits rewrite previous rates | `src/lib.rs:19–58,1572–1579,1826–1841,3353–3359` uses one earliest date across habits and applies each current target and schedule retroactively. A new daily habit completed today can score 1/7. Store a creation date and effective dates for schedule and target changes. Define migration rules for old records. |
| Best streak can shrink after a miss | `src/lib.rs:1585–1590,1886–1892,2464–2475` uses the highest current streak for sharing, while the yearly calculation ignores freezes and weekly rest days. Label current streaks explicitly and use a common evaluator for historical records. |

## Other functional issues

- **Schedules** — `ReminderScheduler.java:222–244` and `ReminderReceiver.java:88–94` schedule daily without checking custom days, skips or completion. Pass schedule information through the bridge and check eligibility at delivery.
- **Water actions** — `ReminderActionReceiver.java:91–130` identifies water by two English titles. Rename or remove the habit and the four alarms can continue with an ineffective Mark Done button. Persist a stable association and cancel the alarms when unlinked.
- **Notification IDs** — `ReminderActionReceiver.java:88–97` rejects notification IDs from 9999 upward, so habit 4999 and higher cannot be completed this way. Pass a separate habit ID and action type. Avoid reuse of old IDs after deletion and restart.
- **Undo** — `src/lib.rs:937,3100–3169,3670–3673` recalculates IDs from live habits while deleted ones can still be restored. Deleting the highest ID, restoring missing defaults, then undoing can create duplicate IDs. Reserve queued IDs or persist a monotonic counter. Invalidate undo on destructive history changes.
- **Backup size** — `MainActivity.java:127–146,191` exports without the 2 MiB import limit and shares the entire text in an Intent. Large backups can be impossible to restore. Stream a file attachment, run document I/O off the UI thread, and test export/import at the size boundary.
- **Time and date** — `src/lib.rs:229–264,910,1450,2213–2215,2819` caches the timezone offset at launch. An idle timeline has no clock refresh, and Skip reads the selected date before rollover. Refresh on resume, midnight and timezone changes, and update the time marker periodically.
- **Settings** — `src/lib.rs:1066–1078,2218–2219` overwrites the saved start tab and week start. The corresponding Slint callbacks appear unused. Either expose and honor overrides or remove these settings and document device defaults.
- **Reordering** — `src/lib.rs:2128–2130,2850–2863` only swaps habits sharing a time. Disable impossible moves or explain the restriction in `ui/app.slint:3238`.
- **Android backend** — The local patch in `vendor/i-slint-backend-android-activity/androidwindowadapter.rs:211–214,432–435` clears the long-press timer immediately after installing it. Clear stale gestures before creating the timer. Test native context menus separately from the habit card, which uses its own timer in `ui/components.slint:233`.

## Engineering priorities

1. Add regression cases for invalid imports, interrupted writes, concurrent notification actions, and undo. Use one versioned storage implementation and keep existing TSV files readable.
2. Extract date, schedule, statistics and storage logic from `src/lib.rs`. Inject a clock for reproducible rollover and timezone tests. Split `ui/app.slint` by screen and add accessible names and roles to custom controls.
3. Avoid rebuilding the entire note history and every habit model on each search keystroke at `src/lib.rs:2010–2190,2430`. Measure scrolling and typing with several years of history.
4. Fix the existing CI failures. Add locked unit tests and Android compilation to `.github/workflows/check.yml`. Host lint alone excludes the Android entry point. Test the minimum supported Android version, notification permissions, reboot, restore and gesture cancellation on devices.
5. In `build-apk.sh`, use environment-based signing password inputs, validate the build mode, and use a locked Cargo build. Document that the debug path still compiles optimized Rust.

## Verification

- All five existing Rust tests passed. Temporary probes compiled from the original Rust functions reproduced the freeze, 43% weekly score and 365-day cap. The probes were outside the repository.
- Formatting check failed. Clippy with all targets and warnings treated as errors failed, including unused Android-only code on the host and lint findings in shared code.
- Bash syntax passed. The vendored backend was compared with the locally cached Slint 1.19.1 source. Only androidwindowadapter.rs differed.
- Java compilation against Android 35 passed with deprecation warnings. The ARM64 Cargo check passed with ANDROID_JAR and ANDROID_PLATFORM set as in the build script. APK linking, signing, and runtime behavior remain unverified.

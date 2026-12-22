# Improved — Habit Tracker (Android)

A fast, minimal, **100% offline** Android habit tracker built with **Slint 1.19 + Rust** and minimal Android Java helpers.

**Version:** `1.1.2 beta`
**Package:** `com.app.improved`  
**Author:** Deepak

## Highlights
- **Today Timeline:** 14 distinct task accent colors, time-slot grouping (`Morning`, `Afternoon`, `Evening`, `Anytime`), live current-time marker, animated Water progress and quick-add buttons, long-press Edit, manual reorder, Skip / Rest day, and Undo delete toast.
- **Custom Days Frequency:** `Daily`, `Weekdays`, `3x / week`, or custom `M T W T F S S` bitmask schedule.
- **Stats & Insights:** Habits, Mood, Trends and Calendar tabs. Share a habit report for the selected date range.
- **Daily Note & Mood Log:** Quick 1-line note & 4-level mood selector (`Low`, `Okay`, `Good`, `Great`).
- **Smart Local Reminders:** Notification-based reminders with `cute_notification.mp3` sound, **Quiet hours**, **Daily summary**, **`Mark Done` / `Snooze 15m`** quick actions, and `BootReceiver` restore after reboot.
- **Privacy & Backups:** Zero `INTERNET` permission, zero ads, zero tracking, `allowBackup="false"`, `data_extraction_rules.xml` lockdown, SAF Export / Import TSV, Share backup, and optional weekly local copies.
- **Branding & Polish:** Bundled **Poppins** typography, `Im.` adaptive & monochrome launcher icon, a floating bottom bar with Today, Journal, Stats and Settings labels, a centered Add Habit button and a theme-aware selection indicator.

## Build (Release APK)
1. Ensure Android SDK (platform `35`, build-tools `35.0.0`), NDK (`29.0.14206865`), `cargo-ndk`, and `aarch64-linux-android` target are installed.
2. Create your own release keystore and gitignored `android/release-signing.properties`:
   ```properties
   STORE_FILE=/path/to/improved-release.jks
   KEY_ALIAS=improved
   STORE_PASSWORD=<your-password>
   KEY_PASSWORD=<your-password>
   ```
3. Run:
   ```bash
   ./build-apk.sh
   ```
   Output: `build/apk/improved-1.1.2-beta.apk`

## Tech Stack & Licenses
- **Slint UI (1.19)** — GPL-3.0 / Royalty-free / Commercial
- **Rust (Edition 2021)** — MIT / Apache-2.0
- **android-activity (0.6)** — MIT / Apache-2.0
- **jni (0.22)** — MIT / Apache-2.0
- **Poppins Font Family** — SIL Open Font License 1.1
- **Android SDK / AlarmManager** — Apache-2.0

## Data and privacy

The app keeps a versioned TSV in private storage. Both the app and Android notification receivers use the Rust storage module. It writes a temporary file and replaces the old one only after synchronization. If a save fails, retry from the error banner before closing the app.

- Existing six- through nine-column habit rows remain readable. The app estimates a legacy habit’s start from its earliest check-in or skip, falling back to the migration day. Older files do not contain prior target or schedule changes.
- New saves include dated schedule and target rules, a persistent water habit association, an ID counter and a final record count. Export a copy before installing an older build, which may discard these fields.
- Import validates the whole candidate and asks before replacing data. A private copy of the previous file is retained after restore. Clearing or purging history also attempts to remove that copy. The storage and import limit is 32 MiB.
- Weekly backup is off by default. Open Settings → Privacy & data → Weekly backup to retain 4 or 12 automatic copies. The app checks on launch and when enabling the feature. Android 10 and newer use Downloads/Improved. Older versions use app-specific Downloads/Improved.
- Exports and shared files include notes and mood logs in plain text. Clearing history does not delete exported copies. Sharing grants read access to a temporary file. The app cleans up shared snapshots older than a day at launch.

## Water tracking

Open **Settings → Reminders & haptics → Edit water goal & times**, or long-press the linked Water habit. Enter a daily goal in ml and save changes.

- **Fixed** starts with `07:00, 12:00, 17:00, 22:00`. Edit all four in 24-hour format. Use **Restore default times** to revert them.
- **1 hr**, **2 hrs** and **3 hrs** start at wake-up and exclude sleep time. Overnight windows work too. Up to two extra reminders are merged with the schedule, ignoring duplicates and times outside the interval window.
- Tap the Water card to choose 250 ml, 500 ml, 750 ml or 1 L per tap. Tap the ring to log the saved amount up to the selected day’s goal. Reset intake is available inside the card. Water notification and widget actions add 250 ml.
- The app checks the daily goal before delivering a reminder. Quiet hours and both reminder switches apply. Android may delay alarms. The goal resets at local midnight even when an interval crosses midnight.
- Version 5 backups store water amounts in ml and include both schedules. For earlier backups the app treats a count as one litre unless the unit was explicitly ml. Dated goal changes and prior intake use the same conversion.

## Settings

- **Personalization** controls the greeting, launch screen, first weekday, timeline order and optional monthly streak freeze. Search, Daily Reflection and streaks are always available, including after restoring older backups.
- **Appearance** has one theme selector for System, Light and Dark, plus accent colors, AMOLED black, compact layout, larger text and reduced motion.
- **Reminders & haptics** groups Water, quiet hours, daily summaries and vibration. Dependent controls appear when enabled.
- **Privacy & data** contains app lock and backups. Save backup opens Android’s file picker. Reset and deletion actions require a second tap.
- **About** includes the privacy policy and licenses.

## Reading statistics

Habits shows the current streak of days with at least 80% completion, the longest streak for an individual habit and lifetime check-ins. The date range applies to completion, per-habit rates, sharing and Mood. Trends shows long-term patterns. Calendar uses the displayed month.

Today and calendar percentages use scheduled, unskipped habits. Three-times-weekly habits show daily activity and a separate weekly quota. The per-habit rate counts up to three completed days per calendar week, capped by the number of eligible days in the selected range. All time groups long histories into at most 30 bars. Week start follows the device on first launch and can be changed in Settings.

## Development checks

Run `cargo fmt -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked`. With the Android toolchain above, `./build-apk.sh --debug` builds an optimized ARM64 Rust library and signs the APK with the local debug key. Release signing passes password environment variable names to apksigner. Keep signing properties private.

See [Android verification](ANDROID_CHECKS.md) for device checks.

## Personalization and privacy

- Long press to edit, skip or delete a habit. Drag the habit icon to reorder. Pausing and archiving take effect on the current date. Use the corresponding Today filter to bring habits back.
- New habit fields support an interval of 2–31 days, monthly goals, two extra reminder times, a description and an optional unit. Monthly rates count up to the chosen quota per month. The activity grid shows individual days. The missed-day summary excludes flexible quotas.
- Open Daily Reflection to search saved entries and filter pins. Expand the editor for custom tags. Drafts are saved locally while typing and on closing the sheet. Version 4 backups include drafts, pins and descriptions in plain text.
- App lock uses the device screen lock, with strong biometric authentication available on Android 11 and newer. It hides widget details and reminder actions. It does not encrypt files. Device lock settings stay on the device.
- Today check-ins and draft writes use a single pending background snapshot. The next write, import or widget operation waits for that snapshot before accessing the store.

## Check-ins, targets and weekly reviews

- **Stats → Calendar → Edit** opens a habit entry for the selected date. Enter the exact count or choose Mark done, Skip, or Clear entry. Available rows include scheduled habits and entries with recorded progress or a skip.
- **Habit details → Plan targets** schedules a count or volume for a future date. You can save several dates and remove individual future changes by entering their date. Past check-ins are evaluated against the target that applied on their date.
- **Habit details → Move reminder** moves the next scheduled reminder to a later time today. The regular schedule resumes tomorrow. Quiet hours and the Water reminder window still apply.
- **Stats → Trends → Weekly review** saves what went well, what was difficult, and a focus for next week. Reviews use Monday through Sunday. Use Previous week and Next week to revisit saved reviews.

Version 6 backup files include planned targets and weekly reviews as plain text. The app can read previous backup versions. Save a separate copy before switching back to an older app build.

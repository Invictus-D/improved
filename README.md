<div align="center">

<img src="assets/logo-round.png" alt="Improved App Logo" width="112" height="112" />

# Improved

**A fast, minimal, 100% offline habit tracker for Android.**

Built with **Slint 1.19** + **Rust** and minimal Android Java helpers — no accounts, no ads, no tracking, and zero `INTERNET` permission.

[![Version](https://img.shields.io/badge/version-1.1.2--beta-F97316?style=flat-square)](CHANGELOG.md)
[![Platform](https://img.shields.io/badge/platform-Android-3DDC84?style=flat-square&logo=android&logoColor=white)](ANDROID_CHECKS.md)
[![Rust](https://img.shields.io/badge/Rust-2021-orange?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Slint](https://img.shields.io/badge/UI-Slint%201.19-2379F4?style=flat-square)](https://slint.dev/)
[![Offline](https://img.shields.io/badge/privacy-100%25%20offline-111827?style=flat-square)](#privacy--data)

[Features](#-features) · [Water Tracking](#-water-tracking) · [Statistics](#-statistics) · [Build](#-build-from-source) · [Tech Stack](#-tech-stack--licenses) · [Credits](#-credits)

</div>

---

## ✨ Features

| Area | Highlights |
| :--- | :--- |
| **Today Timeline** | 14 distinct task accent colors, time-slot grouping (`Morning`, `Afternoon`, `Evening`, `Anytime`), live current-time marker, animated Water card, long-press Edit, drag-to-reorder, Skip / Rest day, and Undo delete toast. |
| **Flexible Scheduling** | `Daily`, `Weekdays`, `3x / week`, custom `M T W T F S S` bitmask, custom day intervals (2–31 days), and monthly quotas. |
| **Stats & Insights** | `Overview`, `Calendar`, and `Insights` tabs with quota-aware completion totals, animated Completion area + line chart, activity heatmap, mood breakdown, and shareable habit reports. |
| **Journal & Mood** | Daily Reflection with 4-level mood selector (`Low`, `Okay`, `Good`, `Great`), pinned entries, custom tags, full-text search, and local draft auto-save. |
| **Smart Reminders** | Local notification reminders with `cute_notification.mp3` sound, **Quiet hours**, **Daily summary**, **`Mark Done` / `Snooze 15m`** actions, and `BootReceiver` restore after reboot. |
| **Widgets & App Lock** | Home-screen check-in widget and optional device-authenticated app lock (biometric / screen lock) with `FLAG_SECURE` lock curtain. |
| **Privacy & Backups** | Zero `INTERNET` permission, zero ads, zero telemetry, `allowBackup="false"`, `data_extraction_rules.xml` lockdown, SAF Export / Import TSV, Share backup, and optional weekly local copies. |
| **Design & Polish** | Bundled **Poppins** typography, **Sunset Streak** adaptive & monochrome launcher icon, warm obsidian dark palette (`#FBBF24 → #F97316 → #FB7185`), floating bottom navigation bar (`Today`, `Journal`, `Stats`, `Settings`), centered Add Habit button, and theme-aware styling (`System`, `Light`, `Dark`, `AMOLED`). |

---

## 🧭 App Overview

### Navigation & Settings

- **Personalization:** Greeting, launch screen, first weekday, timeline order, and optional monthly streak freeze. Search, Daily Reflection, and streaks remain available even after restoring older backups.
- **Appearance:** Single theme selector (`System`, `Light`, `Dark`), accent colors, AMOLED black mode, compact layout, larger text, and reduced motion.
- **Reminders & haptics:** Water reminders, quiet hours, daily summaries, and vibration controls. Dependent options appear automatically when enabled.
- **Privacy & data:** Device-authenticated app lock, manual SAF backup/restore, optional weekly local copies, and double-tap confirmation for reset/delete actions.
- **About:** Built-in Privacy Policy and open-source Licenses.

### Check-ins, Targets & Weekly Reviews

- **Edit Past Entries (`Stats → Calendar → Edit`):** Pick a date to set an exact count, or choose *Mark done*, *Skip*, or *Clear entry*.
- **Planned Targets (`Habit details → Plan targets`):** Schedule future count or volume changes by date without altering how earlier days are evaluated.
- **Reschedule Today (`Habit details → Move reminder`):** Shift the next reminder to a later time today; the regular schedule resumes tomorrow.
- **Weekly Review (`Stats → Trends → Weekly review`):** Reflect on what went well, what was difficult, and next week's focus (Monday–Sunday) with navigation across saved weeks.

---

## 💧 Water Tracking

Open **Settings → Reminders & haptics → Edit water goal & times**, or long-press the linked Water habit to configure your daily goal (in `ml`) and schedule:

- **Fixed schedule:** Defaults to `07:00, 12:00, 17:00, 22:00` (24-hour format) with a one-tap **Restore default times** option.
- **Interval schedule:** `1 hr`, `2 hrs`, or `3 hrs` starting from wake-up time and excluding sleep time (supports overnight windows). Up to two extra reminders merge into the schedule.
- **Quick logging:** Choose `250 ml`, `500 ml`, `750 ml`, or `1 L` per tap on the Water card. Tap the ring to log intake up to the daily goal, or reset inside the card. Notification and widget actions add `250 ml`.
- **Smart delivery:** Checks the daily goal, quiet hours, and reminder switches before alerting. The daily goal resets at local midnight.

---

## 📊 Statistics

- **Overview:** Current streak (days with ≥ 80% completion), longest individual habit streak, and lifetime check-ins. The selected date range applies to completion rate, per-habit rates, sharing, and Mood.
- **Calendar:** Displays the active month with editable past entries.
- **Insights / Trends:** Long-term completion patterns and heatmaps with fixed colors for completion, missed days, and no data.

> Today and Calendar percentages use scheduled, unskipped habits. Weekly (`3x / week`) and monthly quotas count eligible completions per period, while long histories in *All time* group into at most 30 chart points.

---

## 🔐 Privacy & Data

Improved stores data locally in a **versioned TSV file** inside private app storage, shared by both the app UI and Android notification receivers through the Rust storage module.

<details>
<summary><strong>Storage format, backups & security details</strong></summary>

- **Atomic writes:** Writes to a temporary file and replaces the previous store only after synchronization. If a save fails, retry from the error banner before closing the app.
- **Backward compatibility:** Reads legacy 6–9 column rows and older backup versions seamlessly. New saves include dated schedule/target rules (v6), water settings (v5), drafts/pins/descriptions (v4), a persistent water habit association, an ID counter, and a final record count. Export a copy before downgrading to an older build.
- **Safe restore:** Import validates the entire candidate file before asking to replace data and retains a private backup copy of the previous file. Clearing or purging history attempts to remove that copy as well. Storage and import limit is **32 MiB**.
- **Weekly local backups:** Off by default. Enable under **Settings → Privacy & data → Weekly backup** to keep `4` or `12` automatic copies in `Downloads/Improved` (Android 10+) or app-specific `Downloads/Improved` (older versions).
- **Plain-text exports:** Exported and shared files contain notes and mood logs in plain text. Clearing in-app history does not delete exported files. Shared temporary snapshots older than a day are cleaned up on launch.
- **App Lock:** Uses the device screen lock (with strong biometric auth on Android 11+), hides widget details and reminder actions, and does **not** encrypt local files.
- **Background save serialization:** Check-ins and draft writes use a pending background snapshot; subsequent writes, imports, or widget operations wait for completion before accessing the store.

</details>

---

## 🛠️ Build from Source

### Prerequisites

- **Android SDK** — Platform `35`, Build-Tools `35.0.0`
- **Android NDK** — `29.0.14206865`
- **Rust toolchain** with `aarch64-linux-android` target and [`cargo-ndk`](https://github.com/bbqsrc/cargo-ndk)

### Release APK

1. Create your own release keystore and a gitignored `android/release-signing.properties` file:
   ```properties
   STORE_FILE=/path/to/improved-release.jks
   KEY_ALIAS=improved
   STORE_PASSWORD=<your-password>
   KEY_PASSWORD=<your-password>
   ```
2. Build the APK:
   ```bash
   ./build-apk.sh
   ```
   Output: `build/apk/improved-1.1.2-beta.apk`

> Use `./build-apk.sh --debug` to build an optimized ARM64 Rust library signed with the local debug key. Keep signing properties private.

### Development Checks

```bash
cargo fmt -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

See [ANDROID_CHECKS.md](ANDROID_CHECKS.md) for device verification steps and [CHANGELOG.md](CHANGELOG.md) for release notes.

---

## 🧩 Tech Stack & Licenses

| Technology | Role | License |
| :--- | :--- | :--- |
| [**Slint UI**](https://slint.dev/) `(1.19)` | Native cross-platform UI toolkit | GPL-3.0 / Royalty-free / Commercial |
| [**Rust**](https://www.rust-lang.org/) `(Edition 2021)` | Core logic, stats & atomic persistence | MIT / Apache-2.0 |
| [**android-activity**](https://crates.io/crates/android-activity) `(0.6)` | Android NativeActivity lifecycle bridge | MIT / Apache-2.0 |
| [**jni**](https://crates.io/crates/jni) `(0.22)` | Rust ↔ Android Java interop | MIT / Apache-2.0 |
| [**Poppins**](https://fonts.google.com/specimen/Poppins) | Bundled app & logo typography | SIL Open Font License 1.1 |
| **Android SDK / AlarmManager** | Notifications, SAF backups, widgets & haptics | Apache-2.0 |

---

## 🙏 Credits

Built with love using [**Slint UI**](https://slint.dev/) — a declarative, lightweight GUI toolkit for native apps.

<p align="center">
  <a href="https://slint.dev/">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="assets/MadeWithSlint-logo-dark.svg" />
      <source media="(prefers-color-scheme: light)" srcset="assets/MadeWithSlint-logo-light.svg" />
      <img alt="Made with Slint" src="assets/MadeWithSlint-logo-light.svg" width="220" />
    </picture>
  </a>
</p>

---

<div align="center">

**Improved** · `com.app.improved` · Version `1.1.2 beta`  
Made by **Deepak** ([`@Invictus-D`](https://github.com/Invictus-D))

</div>

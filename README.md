# Improved — Habit Tracker (Android)

A fast, minimal, **100% offline** Android habit tracker built with **Slint 1.19 + Rust** and minimal Android Java helpers.

**Version:** `1.0 beta`  
**Package:** `com.app.improved`  
**Author:** Deepak

## Highlights
- **Today Timeline:** 14 distinct task accent colors, time-slot grouping (`Morning`, `Afternoon`, `Evening`, `Anytime`), live current-time marker, multi-step Water ring (`0/4`), long-press Edit, manual reorder, Skip / Rest day, and Undo delete toast.
- **Custom Days Frequency:** `Daily`, `Weekdays`, `3x / week`, or custom `M T W T F S S` bitmask schedule.
- **Stats & Insights:** Completion gauge, `7D / 14D / 30D / All` daily graph, mood history graph, tappable calendar heatmap, per-habit breakdown, streaks with monthly **1 free miss** protection, Year in Review, and shareable stats summary.
- **Daily Note & Mood Log:** Quick 1-line note & 4-level mood selector (`Low`, `Okay`, `Good`, `Great`).
- **Smart Local Reminders:** Notification-based reminders with `cute_notification.mp3` sound, **Quiet hours**, **Daily summary**, **`Mark Done` / `Snooze 15m`** quick actions, and `BootReceiver` restore after reboot.
- **Privacy & Backups:** Zero `INTERNET` permission, zero ads, zero tracking, `allowBackup="false"`, `data_extraction_rules.xml` lockdown, SAF Export / Import TSV, Share backup, and weekly local auto-backup to `Downloads/Improved`.
- **Branding & Polish:** Bundled **Poppins** typography, `Im.` adaptive & monochrome launcher icon, animated Dark/Light toggle, and 5-icon centered navbar pill.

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
   Output: `build/apk/improved-1.0-beta.apk`

## Tech Stack & Licenses
- **Slint UI (1.19)** — GPL-3.0 / Royalty-free / Commercial
- **Rust (Edition 2021)** — MIT / Apache-2.0
- **android-activity (0.6)** — MIT / Apache-2.0
- **jni (0.22)** — MIT / Apache-2.0
- **Poppins Font Family** — SIL Open Font License 1.1
- **Android SDK / AlarmManager** — Apache-2.0

package com.app.improved;

import android.Manifest;
import android.app.Activity;
import android.app.NativeActivity;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.os.Handler;
import android.os.Looper;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.os.VibratorManager;
import android.provider.MediaStore;
import android.widget.Toast;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

public class MainActivity extends NativeActivity {
    private static final int REQ_EXPORT_TSV = 101;
    private static final int REQ_IMPORT_TSV = 102;
    private static final String DATA_FILE = "habits_v2.tsv";

    private static final int MAX_IMPORT_BYTES = 2 * 1024 * 1024; // 2 MB safety limit

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        ReminderScheduler.scheduleAll(this);
        new Thread(this::maybeRunWeeklyAutoBackup, "auto-backup").start();
    }

    // Called from Rust via JNI 1s after user clicks "Get Started" on onboarding
    public void requestNotificationPermissionDelayed() {
        if (Build.VERSION.SDK_INT >= 33) {
            new Handler(Looper.getMainLooper()).postDelayed(() -> {
                if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
                        != PackageManager.PERMISSION_GRANTED) {
                    requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, 42);
                }
            }, 1000);
        }
    }

    private void maybeRunWeeklyAutoBackup() {
        File localFile = new File(getFilesDir(), DATA_FILE);
        if (!localFile.exists() || localFile.length() == 0) return;
        SharedPreferences prefs = getSharedPreferences("backup_prefs", Context.MODE_PRIVATE);
        long now = System.currentTimeMillis();
        long last = prefs.getLong("last_auto_backup_ms", 0L);
        long weekMs = 7L * 24L * 60L * 60L * 1000L;
        if (now - last < weekMs) return;

        if (writeBackupToDownloads(localFile)) {
            prefs.edit().putLong("last_auto_backup_ms", now).apply();
        }
    }

    private boolean writeBackupToDownloads(File localFile) {
        String stamp = new SimpleDateFormat("yyyy-MM-dd", Locale.US).format(new Date());
        String filename = "improved_backup_" + stamp + ".tsv";
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                ContentValues values = new ContentValues();
                values.put(MediaStore.Downloads.DISPLAY_NAME, filename);
                values.put(MediaStore.Downloads.MIME_TYPE, "text/tab-separated-values");
                values.put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/Improved");
                Uri uri = getContentResolver().insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values);
                if (uri == null) return false;
                try (InputStream in = new FileInputStream(localFile);
                     OutputStream out = getContentResolver().openOutputStream(uri)) {
                    if (out == null) {
                        getContentResolver().delete(uri, null, null);
                        return false;
                    }
                    copyStream(in, out);
                    return true;
                } catch (Exception e) {
                    getContentResolver().delete(uri, null, null);
                    return false;
                }
            } else {
                File dir = new File(getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS), "Improved");
                if (!dir.exists()) dir.mkdirs();
                File dst = new File(dir, filename);
                try (InputStream in = new FileInputStream(localFile);
                     OutputStream out = new FileOutputStream(dst)) {
                    copyStream(in, out);
                    return true;
                }
            }
        } catch (Exception ignored) {
            return false;
        }
    }

    // Called from Rust via JNI: opens Android Share Sheet with formatted stats report
    public void shareStatsReport(String text) {
        runOnUiThread(() -> {
            try {
                Intent share = new Intent(Intent.ACTION_SEND);
                share.setType("text/plain");
                share.putExtra(Intent.EXTRA_SUBJECT, "Improved Stats Summary");
                share.putExtra(Intent.EXTRA_TEXT, text == null ? "" : text);
                startActivity(Intent.createChooser(share, "Share stats summary"));
            } catch (Exception e) {
                Toast.makeText(this, "Share failed", Toast.LENGTH_SHORT).show();
            }
        });
    }

    // Called from Rust via JNI: opens Android Share Sheet with full TSV backup text
    public void shareBackupTsv() {
        runOnUiThread(() -> {
            File localFile = new File(getFilesDir(), DATA_FILE);
            if (!localFile.exists()) {
                Toast.makeText(this, "No data to share yet", Toast.LENGTH_SHORT).show();
                return;
            }
            try (InputStream in = new FileInputStream(localFile);
                 ByteArrayOutputStream baos = new ByteArrayOutputStream()) {
                byte[] buf = new byte[4096];
                int n;
                while ((n = in.read(buf)) != -1) {
                    baos.write(buf, 0, n);
                }
                String tsv = new String(baos.toByteArray(), StandardCharsets.UTF_8);
                Intent share = new Intent(Intent.ACTION_SEND);
                share.setType("text/plain");
                share.putExtra(Intent.EXTRA_SUBJECT, "Improved Habit Tracker Backup");
                share.putExtra(Intent.EXTRA_TEXT, tsv);
                startActivity(Intent.createChooser(share, "Share backup TSV"));
            } catch (Exception e) {
                Toast.makeText(this, "Share failed", Toast.LENGTH_SHORT).show();
            }
        });
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (resultCode != Activity.RESULT_OK || data == null || data.getData() == null) {
            return;
        }
        Uri uri = data.getData();
        File localFile = new File(getFilesDir(), DATA_FILE);

        if (requestCode == REQ_EXPORT_TSV) {
            if (!localFile.exists()) {
                Toast.makeText(this, "No data to export yet", Toast.LENGTH_SHORT).show();
                return;
            }
            try (InputStream in = new FileInputStream(localFile);
                 OutputStream out = getContentResolver().openOutputStream(uri)) {
                if (out == null) {
                    Toast.makeText(this, "Export failed", Toast.LENGTH_SHORT).show();
                    return;
                }
                copyStream(in, out);
                Toast.makeText(this, "Backup exported!", Toast.LENGTH_SHORT).show();
            } catch (Exception e) {
                Toast.makeText(this, "Export failed: " + e.getMessage(), Toast.LENGTH_LONG).show();
            }
        } else if (requestCode == REQ_IMPORT_TSV) {
            File tmpFile = new File(getFilesDir(), DATA_FILE + ".import.tmp");
            try (InputStream in = getContentResolver().openInputStream(uri);
                 ByteArrayOutputStream baos = new ByteArrayOutputStream()) {
                if (in == null) {
                    Toast.makeText(this, "Import failed", Toast.LENGTH_SHORT).show();
                    return;
                }
                byte[] buf = new byte[8192];
                int len;
                int total = 0;
                while ((len = in.read(buf)) != -1) {
                    total += len;
                    if (total > MAX_IMPORT_BYTES) {
                        Toast.makeText(this, "Backup file too large (max 2 MB)", Toast.LENGTH_LONG).show();
                        return;
                    }
                    baos.write(buf, 0, len);
                }
                byte[] payload = baos.toByteArray();
                String text = new String(payload, StandardCharsets.UTF_8);
                if (!isValidBackupTsv(text)) {
                    Toast.makeText(this, "Invalid backup file format", Toast.LENGTH_LONG).show();
                    return;
                }
                try (OutputStream out = new FileOutputStream(tmpFile)) {
                    out.write(payload);
                    out.flush();
                }
                if (!tmpFile.renameTo(localFile)) {
                    try (InputStream ti = new FileInputStream(tmpFile);
                         OutputStream lo = new FileOutputStream(localFile)) {
                        copyStream(ti, lo);
                    }
                    tmpFile.delete();
                }
                Toast.makeText(this, "Backup imported! Reloading...", Toast.LENGTH_SHORT).show();
                // Clean restart so Rust reloads habits, notes, moods & preferences fresh
                Intent restart = getPackageManager().getLaunchIntentForPackage(getPackageName());
                if (restart != null) {
                    restart.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
                    startActivity(restart);
                }
                finish();
                Runtime.getRuntime().exit(0);
            } catch (Exception e) {
                tmpFile.delete();
                Toast.makeText(this, "Import failed: " + e.getMessage(), Toast.LENGTH_LONG).show();
            }
        }
    }

    private static boolean isValidBackupTsv(String text) {
        if (text == null || text.trim().isEmpty()) return false;
        if (text.contains("#DARK\t") || text.contains("#PREFS\t") || text.contains("#ONBOARD\t")) {
            return true;
        }
        // Fallback: allow raw habit-only TSV with at least one 8+ column tab-separated line
        for (String line : text.split("\\r?\\n")) {
            String trimmed = line.trim();
            if (trimmed.isEmpty() || trimmed.startsWith("#")) continue;
            if (trimmed.split("\t", -1).length >= 8) return true;
        }
        return false;
    }

    private static void copyStream(InputStream in, OutputStream out) throws Exception {
        byte[] buf = new byte[8192];
        int len;
        while ((len = in.read(buf)) != -1) {
            out.write(buf, 0, len);
        }
        out.flush();
    }

    // Called from Rust via JNI on check-in tap for a crisp 18ms haptic tick
    public void vibrateTick() {
        Vibrator v;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            VibratorManager vm = (VibratorManager) getSystemService(Context.VIBRATOR_MANAGER_SERVICE);
            v = vm == null ? null : vm.getDefaultVibrator();
        } else {
            v = (Vibrator) getSystemService(Context.VIBRATOR_SERVICE);
        }
        if (v == null || !v.hasVibrator()) return;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            v.vibrate(VibrationEffect.createOneShot(18, VibrationEffect.DEFAULT_AMPLITUDE));
        } else {
            v.vibrate(18);
        }
    }

    // Called from Rust via JNI when a habit with a custom AM/PM time is added/edited
    public void scheduleHabit(int habitId, String title, int hour24, int minute) {
        ReminderScheduler.scheduleHabitReminder(this, habitId, title, hour24, minute);
    }

    // Called from Rust via JNI when a habit is deleted or its time is set to Any time
    public void cancelHabit(int habitId) {
        ReminderScheduler.cancelHabitReminder(this, habitId);
    }

    // Called from Rust via JNI from the Settings page
    public void setRemindersEnabled(boolean enabled) {
        ReminderScheduler.setRemindersEnabled(this, enabled);
    }

    public void setWaterRemindersEnabled(boolean enabled) {
        ReminderScheduler.setWaterRemindersEnabled(this, enabled);
    }

    public void setQuietHours(boolean enabled, int startHour, int endHour) {
        ReminderScheduler.setQuietHours(this, enabled, startHour, endHour);
    }

    public void setDailySummary(boolean enabled, int hour24) {
        ReminderScheduler.setDailySummary(this, enabled, hour24);
    }

    public void backupNow() {
        new Thread(() -> {
            File localFile = new File(getFilesDir(), DATA_FILE);
            if (!localFile.exists() || localFile.length() == 0) {
                runOnUiThread(() -> Toast.makeText(this, "No data to back up yet", Toast.LENGTH_SHORT).show());
                return;
            }
            boolean ok = writeBackupToDownloads(localFile);
            if (ok) {
                getSharedPreferences("backup_prefs", Context.MODE_PRIVATE)
                    .edit()
                    .putLong("last_auto_backup_ms", System.currentTimeMillis())
                    .apply();
                runOnUiThread(() -> Toast.makeText(this, "Saved to Downloads/Improved", Toast.LENGTH_SHORT).show());
            } else {
                runOnUiThread(() -> Toast.makeText(this, "Backup failed", Toast.LENGTH_SHORT).show());
            }
        }, "manual-backup").start();
    }

    public String getLastBackupLabel() {
        long ms = getSharedPreferences("backup_prefs", Context.MODE_PRIVATE)
            .getLong("last_auto_backup_ms", 0L);
        if (ms <= 0L) return "No backup yet";
        String fmt = new SimpleDateFormat("d MMM, HH:mm", Locale.US).format(new Date(ms));
        return "Last backup: " + fmt;
    }

    // Called from Rust via JNI at startup so day rollover & time marker use the device timezone.
    public int getUtcOffsetSeconds() {
        return java.util.TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000;
    }

    // Called from Rust via JNI at startup so week start (Mon/Sun) matches the device locale/country.
    public boolean isWeekStartSunday() {
        return java.util.Calendar.getInstance().getFirstDayOfWeek() == java.util.Calendar.SUNDAY;
    }

    // Storage Access Framework Export / Import TSV (zero storage permissions needed)
    public void exportBackupTsv() {
        runOnUiThread(() -> {
            try {
                Intent i = new Intent(Intent.ACTION_CREATE_DOCUMENT);
                i.addCategory(Intent.CATEGORY_OPENABLE);
                i.setType("text/tab-separated-values");
                i.putExtra(Intent.EXTRA_TITLE, "improved_habits_backup.tsv");
                startActivityForResult(i, REQ_EXPORT_TSV);
            } catch (Exception e) {
                Toast.makeText(this, "Cannot open file saver", Toast.LENGTH_SHORT).show();
            }
        });
    }

    public void importBackupTsv() {
        runOnUiThread(() -> {
            try {
                Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                i.addCategory(Intent.CATEGORY_OPENABLE);
                i.setType("*/*");
                i.putExtra(Intent.EXTRA_MIME_TYPES, new String[]{
                    "text/tab-separated-values",
                    "text/plain",
                    "application/octet-stream"
                });
                startActivityForResult(i, REQ_IMPORT_TSV);
            } catch (Exception e) {
                Toast.makeText(this, "Cannot open file picker", Toast.LENGTH_SHORT).show();
            }
        });
    }
}

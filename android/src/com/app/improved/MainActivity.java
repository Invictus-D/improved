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
import android.app.AlertDialog;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;

import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

public class MainActivity extends NativeActivity {
    private boolean started;
    private android.widget.LinearLayout loading;
    private void loadingPreview() {
        if (started || isFinishing() || isDestroyed() || locked(this)) return;
        float dp = getResources().getDisplayMetrics().density;
        loading = new android.widget.LinearLayout(this);
        loading.setOrientation(android.widget.LinearLayout.VERTICAL);
        loading.setPadding((int)(22*dp),(int)(64*dp),(int)(22*dp),0);
        loading.setBackgroundColor(0xff101013);
        loading.setClickable(true);
        loading.setContentDescription("Loading habits");
        for (int i=0;i<6;i++) {
            android.view.View bar = new android.view.View(this);
            android.graphics.drawable.GradientDrawable shape = new android.graphics.drawable.GradientDrawable();
            shape.setCornerRadius(16*dp);
            shape.setColor(0xff242429);
            bar.setBackground(shape);
            android.widget.LinearLayout.LayoutParams params = new android.widget.LinearLayout.LayoutParams(i==0?(int)(155*dp):-1,(int)((i==0?30:72)*dp));
            params.bottomMargin = (int)(16*dp);
            loading.addView(bar,params);
        }
        addContentView(loading,new android.view.ViewGroup.LayoutParams(-1,-1));
    }
    public void ready() {
        runOnUiThread(() -> {
            started=true;
            if (loading!=null && loading.getParent()!=null) ((android.view.ViewGroup)loading.getParent()).removeView(loading);
            loading=null;
        });
    }
    private android.app.Dialog curtain;
    private boolean authenticating;
    private static final int UNLOCK = 701;
    static boolean locked(Context c) {
        return c.getSharedPreferences("device",0).getBoolean("lock",false);
    }
    private void cover() {
        if (curtain != null || isFinishing() || isDestroyed()) return;
        getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE);
        curtain = new android.app.Dialog(this, android.R.style.Theme_Material_NoActionBar_Fullscreen);
        curtain.setCancelable(false);
        if (curtain.getWindow() != null) {
            curtain.getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE);
        }
        curtain.setContentView(new android.widget.FrameLayout(this));
        curtain.show();
    }
    @Override protected void onPause() {
        if (locked(this)) cover();
        super.onPause();
    }
    @Override protected void onResume() {
        super.onResume();
        syncExactAlarmState();
        if (!locked(this) || authenticating) return;
        android.app.KeyguardManager km = getSystemService(android.app.KeyguardManager.class);
        if (km != null && !km.isDeviceSecure()) {
            getSharedPreferences("device", 0).edit().putBoolean("lock", false).apply();
            getWindow().clearFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE);
            unlock(true);
            Toast.makeText(this, "Screen lock removed; app lock was disabled.", Toast.LENGTH_LONG).show();
            return;
        }
        cover();
        authenticating = true;
        try {
            if (Build.VERSION.SDK_INT >= 30) {
                new android.hardware.biometrics.BiometricPrompt.Builder(this)
                    .setTitle("Unlock Improved")
                    .setAllowedAuthenticators(android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_STRONG |
                        android.hardware.biometrics.BiometricManager.Authenticators.DEVICE_CREDENTIAL)
                    .build().authenticate(new android.os.CancellationSignal(), getMainExecutor(),
                        new android.hardware.biometrics.BiometricPrompt.AuthenticationCallback() {
                            @Override public void onAuthenticationSucceeded(android.hardware.biometrics.BiometricPrompt.AuthenticationResult result) { unlock(true); }
                            @Override public void onAuthenticationError(int code, CharSequence message) { unlock(false); }
                        });
            } else {
                Intent confirm = km == null ? null : km.createConfirmDeviceCredentialIntent("Unlock Improved", null);
                if (confirm == null) {
                    unlock(false);
                    return;
                }
                startActivityForResult(confirm, UNLOCK);
            }
        } catch (RuntimeException unavailable) { unlock(false); }
    }
    private void unlock(boolean ok) {
        authenticating = false;
        if (!ok) { finish(); return; }
        if (curtain != null) {
            if (!isFinishing() && !isDestroyed()) {
                try { curtain.dismiss(); } catch (Exception ignored) {}
            }
            curtain = null;
        }
    }
    @Override protected void onDestroy() {
        permissionHandler.removeCallbacksAndMessages(null);
        if (curtain != null) {
            try { curtain.dismiss(); } catch (Exception ignored) {}
            curtain = null;
        }
        if (isFinishing() && pendingRestoreHabitCount.getAndSet(-1) >= 0) {
            finishImport(new File(getFilesDir(), "habits_v2.import"));
        }
        super.onDestroy();
    }
    private final java.util.concurrent.atomic.AtomicInteger pendingLockPrompt =
            new java.util.concurrent.atomic.AtomicInteger(-1);
    private final java.util.concurrent.atomic.AtomicInteger pendingVibrationPrompt =
            new java.util.concurrent.atomic.AtomicInteger(-1);

    public int consumeLockPrompt() {
        return pendingLockPrompt.getAndSet(-1);
    }

    public int consumeVibrationPrompt() {
        return pendingVibrationPrompt.getAndSet(-1);
    }

    public void lockOptions() {
        runOnUiThread(() -> {
            boolean enable = !locked(this);
            if (enable) {
                android.app.KeyguardManager km = getSystemService(android.app.KeyguardManager.class);
                if (km == null || !km.isDeviceSecure()) {
                    Toast.makeText(this, "Set up a device screen lock first", Toast.LENGTH_LONG).show();
                    return;
                }
            }
            pendingLockPrompt.set(enable ? 1 : 0);
        });
    }

    public void setAppLock(boolean enable) {
        runOnUiThread(() -> {
            if (enable) {
                android.app.KeyguardManager km = getSystemService(android.app.KeyguardManager.class);
                if (km == null || !km.isDeviceSecure()) {
                    Toast.makeText(this, "Set up a device screen lock first", Toast.LENGTH_LONG).show();
                    return;
                }
            }
            getSharedPreferences("device", 0).edit().putBoolean("lock", enable).apply();
            if (enable) {
                getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE);
                android.app.NotificationManager nm = getSystemService(android.app.NotificationManager.class);
                if (nm != null) nm.cancelAll();
            } else {
                getWindow().clearFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE);
            }
            refreshWidget();
            Toast.makeText(this, enable ? "App lock enabled" : "App lock disabled", Toast.LENGTH_SHORT).show();
        });
    }

    public void vibrationOptions() {
        int cur = getSharedPreferences("device", 0).getInt("tick", 18);
        pendingVibrationPrompt.set((cur == 8 || cur == 18 || cur == 36) ? cur : 18);
    }

    public void setVibrationDuration(int ms) {
        int clamped = (ms == 8 || ms == 18 || ms == 36) ? ms : 18;
        getSharedPreferences("device", 0).edit().putInt("tick", clamped).apply();
        vibrateTick();
    }

    private static final int REQ_TEST_NOTIFICATIONS = 43;
    private static final int NOTIF_TEST_ID = 2001;

    public void testReminder() {
        runOnUiThread(() -> {
            if (isFinishing() || isDestroyed()) return;
            if (needsNotificationPermission()) {
                requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, REQ_TEST_NOTIFICATIONS);
                Toast.makeText(this, "Allow notifications to test reminders", Toast.LENGTH_SHORT).show();
                return;
            }
            ReminderScheduler.ensureChannel(this);
            Intent launch = new Intent(this, MainActivity.class);
            launch.setFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP);
            int flags = android.app.PendingIntent.FLAG_UPDATE_CURRENT;
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
                flags |= android.app.PendingIntent.FLAG_IMMUTABLE;
            }
            android.app.PendingIntent contentIntent = android.app.PendingIntent.getActivity(this, NOTIF_TEST_ID, launch, flags);
            android.app.Notification.Builder builder;
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                builder = new android.app.Notification.Builder(this, ReminderScheduler.CHANNEL_ID);
            } else {
                builder = new android.app.Notification.Builder(this);
                Uri sound = ReminderScheduler.getSoundUri(this);
                if (sound != null) builder.setSound(sound);
            }
            int smallIcon = getResources().getIdentifier("ic_launcher_monochrome", "mipmap", getPackageName());
            if (smallIcon == 0) smallIcon = android.R.drawable.ic_dialog_info;
            builder.setSmallIcon(smallIcon)
                   .setContentTitle("Improved · Test Reminder")
                   .setContentText("Notifications and sound are working!")
                   .setContentIntent(contentIntent)
                   .setAutoCancel(true);
            android.app.NotificationManager nm = (android.app.NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE);
            if (nm != null) {
                try {
                    nm.notify(NOTIF_TEST_ID, builder.build());
                    Toast.makeText(this, "Test notification sent", Toast.LENGTH_SHORT).show();
                } catch (SecurityException ignored) {
                    Toast.makeText(this, "Notification permission denied", Toast.LENGTH_SHORT).show();
                }
            }
        });
    }
    private static final String[] ICON_ALIASES = {
        ".LauncherSunset",
        ".LauncherEmerald",
        ".LauncherIndigo",
        ".LauncherDaylight"
    };
    private static final java.util.concurrent.ExecutorService ICON_EXEC =
            java.util.concurrent.Executors.newSingleThreadExecutor();
    public void setAppIcon(int index) {
        if (index < 0 || index >= ICON_ALIASES.length) return;
        final String pkg = getPackageName();
        final android.content.pm.PackageManager pm = getApplicationContext().getPackageManager();
        ICON_EXEC.execute(() -> {
            // Enable the target alias FIRST so the launcher never sees zero enabled aliases.
            android.content.ComponentName target = new android.content.ComponentName(pkg, pkg + ICON_ALIASES[index]);
            int enabled = android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_ENABLED;
            int disabled = android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DISABLED;
            if (pm.getComponentEnabledSetting(target) != enabled) {
                pm.setComponentEnabledSetting(target, enabled, android.content.pm.PackageManager.DONT_KILL_APP);
            }
            for (int i = 0; i < ICON_ALIASES.length; i++) {
                if (i == index) continue;
                android.content.ComponentName cn = new android.content.ComponentName(pkg, pkg + ICON_ALIASES[i]);
                if (pm.getComponentEnabledSetting(cn) != disabled) {
                    pm.setComponentEnabledSetting(cn, disabled, android.content.pm.PackageManager.DONT_KILL_APP);
                }
            }
        });
    }
    public void refreshWidget() { HabitWidget.refresh(getApplicationContext()); }
    private static final java.util.concurrent.atomic.AtomicBoolean importing =
            new java.util.concurrent.atomic.AtomicBoolean();

    private static void finishImport(File file) {
        file.delete();
        importing.set(false);
    }

    private static final int REQ_EXPORT_TSV = 101;
    private static final int REQ_IMPORT_TSV = 102;
    private static final String DATA_FILE = "habits_v2.tsv";

    private static final int MAX_IMPORT_BYTES = 32 * 1024 * 1024; // Same limit as the Rust writer.

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        permissionHandler.postDelayed(this::loadingPreview, 350);
        if (locked(this)) cover();
        new Thread(() -> {
            File[] files = getCacheDir().listFiles();
            if (files != null) for (File file : files) {
                if (file.getName().startsWith("share-") && System.currentTimeMillis() - file.lastModified() > 86400000L) file.delete();
            }
            maybeRunWeeklyAutoBackup();
        }, "startup-housekeeping").start();
    }

    private static final int REQ_POST_NOTIFICATIONS = 42;
    private static final String PREF_ASKED_EXACT_ALARM = "asked_exact_alarm";
    private static final String PREF_HAD_EXACT_ALARM = "had_exact_alarm";

    private void syncExactAlarmState() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return;
        android.app.AlarmManager am = (android.app.AlarmManager) getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;
        SharedPreferences prefs = getSharedPreferences("habit_reminders_v4", Context.MODE_PRIVATE);
        boolean canExact = am.canScheduleExactAlarms();
        boolean hadExact = prefs.getBoolean(PREF_HAD_EXACT_ALARM, false);
        if (canExact != hadExact) {
            prefs.edit().putBoolean(PREF_HAD_EXACT_ALARM, canExact).apply();
            if (canExact) {
                ReminderScheduler.scheduleAll(this);
            }
        }
    }

    private boolean needsNotificationPermission() {
        return Build.VERSION.SDK_INT >= 33
                && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
                != PackageManager.PERMISSION_GRANTED;
    }

    private boolean needsExactAlarmPrompt() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return false;
        SharedPreferences prefs = getSharedPreferences("habit_reminders_v4", Context.MODE_PRIVATE);
        if (prefs.getBoolean(PREF_ASKED_EXACT_ALARM, false)) return false;
        android.app.AlarmManager am = (android.app.AlarmManager) getSystemService(Context.ALARM_SERVICE);
        return am != null && !am.canScheduleExactAlarms();
    }

    private final java.util.concurrent.atomic.AtomicBoolean pendingExactAlarmPrompt =
            new java.util.concurrent.atomic.AtomicBoolean(false);

    public boolean consumeExactAlarmPrompt() {
        return pendingExactAlarmPrompt.getAndSet(false);
    }

    private void maybeRequestExactAlarm() {
        if (isFinishing() || isDestroyed() || locked(this) || !needsExactAlarmPrompt()) return;
        SharedPreferences prefs = getSharedPreferences("habit_reminders_v4", Context.MODE_PRIVATE);
        prefs.edit().putBoolean(PREF_ASKED_EXACT_ALARM, true).apply();
        pendingExactAlarmPrompt.set(true);
    }

    public void openExactAlarmSettings() {
        runOnUiThread(() -> {
            if (isFinishing() || isDestroyed()) return;
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
                Toast.makeText(this, "Exact alarms are enabled automatically on this Android version.", Toast.LENGTH_SHORT).show();
                return;
            }
            try {
                Intent intent = new Intent(android.provider.Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM);
                intent.setData(Uri.parse("package:" + getPackageName()));
                startActivity(intent);
            } catch (Exception e) {
                try {
                    Intent fallback = new Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS);
                    fallback.setData(Uri.parse("package:" + getPackageName()));
                    startActivity(fallback);
                } catch (Exception ignored) {
                    Toast.makeText(this, "Open Android Settings to allow Alarms & reminders.", Toast.LENGTH_SHORT).show();
                }
            }
        });
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
        if (grantResults.length > 0 && grantResults[0] == PackageManager.PERMISSION_GRANTED) {
            if (requestCode == REQ_POST_NOTIFICATIONS) {
                maybeRequestExactAlarm();
            } else if (requestCode == REQ_TEST_NOTIFICATIONS) {
                testReminder();
            }
        }
    }

    private final Handler permissionHandler = new Handler(Looper.getMainLooper());
    private final Runnable permissionPromptRunnable = () -> {
        if (isFinishing() || isDestroyed() || locked(this)) return;
        if (needsNotificationPermission()) {
            requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, REQ_POST_NOTIFICATIONS);
            return;
        }
        maybeRequestExactAlarm();
    };

    // Called from Rust via JNI 1s after user clicks "Get Started" on onboarding or when scheduling a reminder
    public void requestNotificationPermissionDelayed() {
        if (!ReminderScheduler.isRemindersEnabled(this)) return;
        permissionHandler.removeCallbacks(permissionPromptRunnable);
        permissionHandler.postDelayed(permissionPromptRunnable, 1000);
    }

    private synchronized void maybeRunWeeklyAutoBackup() {
        File localFile = new File(getFilesDir(), DATA_FILE);
        if (!localFile.exists() || localFile.length() == 0) return;
        SharedPreferences prefs = getSharedPreferences("backup_prefs", Context.MODE_PRIVATE);
        if (prefs.getInt("keep_auto", 0) == 0) return;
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
        String filename = "improved_backup_" + stamp + "_" + System.currentTimeMillis() + ".tsv";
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
                } catch (Exception e) {
                    getContentResolver().delete(uri, null, null);
                    return false;
                }
                rememberCopy(uri);
                return true;
            } else {
                File dir = new File(getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS), "Improved");
                if (!dir.exists()) dir.mkdirs();
                File dst = new File(dir, filename);
                try (InputStream in = new FileInputStream(localFile);
                     OutputStream out = new FileOutputStream(dst)) {
                    copyStream(in, out);
                }
                rememberCopy(Uri.fromFile(dst));
                return true;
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

    private String destination() {
        return Build.VERSION.SDK_INT >= 29 ? "Downloads/Improved" : "app-specific Downloads/Improved";
    }

    private void rememberCopy(Uri uri) {
        SharedPreferences prefs = getSharedPreferences("backup_prefs", MODE_PRIVATE);
        int keep = prefs.getInt("keep_auto", 0);
        String previous = prefs.getString("auto_files", "");
        String[] entries = (uri + (previous.isEmpty() ? "" : "\n" + previous)).split("\n");
        StringBuilder kept = new StringBuilder();
        for (int i = 0; i < entries.length; i++) {
            Uri entry = Uri.parse(entries[i]);
            if (keep > 0 && i >= keep) {
                try {
                    if ("file".equals(entry.getScheme())) {
                        String path = entry.getPath();
                        if (path == null) continue;
                        File old = new File(path);
                        if (old.exists() && !old.delete()) throw new java.io.IOException();
                    } else getContentResolver().delete(entry, null, null);
                    continue;
                } catch (Exception ignored) { /* Retry cleanup after the next successful copy. */ }
            }
            if (kept.length() > 0) kept.append('\n');
            kept.append(entry);
        }
        prefs.edit().putString("auto_files", kept.toString()).apply();
    }

    public void autoBackupOptions() {
        runOnUiThread(() -> {
            SharedPreferences prefs = getSharedPreferences("backup_prefs", MODE_PRIVATE);
            int keep = prefs.getInt("keep_auto", 0);
            new AlertDialog.Builder(this)
                .setTitle("Weekly copies include notes in plain text in " + destination() +
                        ". Clearing history leaves copies. Older automatic copies are removed after a new copy.")
                .setSingleChoiceItems(new String[]{"Off", "Keep last 4", "Keep last 12"},
                    keep == 0 ? 0 : keep == 4 ? 1 : 2, (dialog, index) -> {
                        prefs.edit().putInt("keep_auto", new int[]{0, 4, 12}[index]).apply();
                        dialog.dismiss();
                        if (index > 0) new Thread(this::maybeRunWeeklyAutoBackup, "auto-backup").start();
                    }).setNegativeButton("Cancel", null).show();
        });
    }

    private void message(String text) {
        runOnUiThread(() -> Toast.makeText(this, text, Toast.LENGTH_LONG).show());
    }
    public void saveFailed() { message("Save failed. The previous file is unchanged."); }
    public void readFailed() { message("Cannot read habits. Saving disabled. Restore a backup in Settings."); }

    public void shareBackupTsv() {
        new Thread(() -> {
            File file = new File(getCacheDir(), "share-" + java.util.UUID.randomUUID() + ".tsv");
            try (InputStream in = new FileInputStream(new File(getFilesDir(), DATA_FILE));
                 OutputStream out = new FileOutputStream(file)) {
                copyStream(in, out);
            } catch (Exception e) {
                file.delete();
                message("Could not prepare backup");
                return;
            }
            Uri uri = Uri.parse("content://" + getPackageName() + ".backups/" + file.getName());
            runOnUiThread(() -> {
                Intent share = new Intent(Intent.ACTION_SEND).setType("text/tab-separated-values")
                    .putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                share.setClipData(android.content.ClipData.newRawUri("Improved.tsv", uri));
                try { startActivity(Intent.createChooser(share, "Share backup including notes")); }
                catch (Exception e) { message("Could not share backup"); }
            });
        }, "share-backup").start();
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode == UNLOCK) { unlock(resultCode == RESULT_OK); return; }
        if (resultCode != Activity.RESULT_OK || data == null || data.getData() == null) return;
        Uri uri = data.getData();
        new Thread(() -> {
            if (requestCode == REQ_EXPORT_TSV) {
                try (InputStream in = new FileInputStream(new File(getFilesDir(), DATA_FILE));
                     OutputStream out = getContentResolver().openOutputStream(uri, "wt")) {
                    if (out == null) throw new java.io.IOException("Could not open output stream");
                    copyStream(in, out);
                } catch (Exception e) { message("Export failed"); return; }
                getSharedPreferences("backup_prefs", MODE_PRIVATE).edit()
                        .putLong("last_manual_backup_ms", System.currentTimeMillis()).apply();
                message("Backup exported");
            } else if (requestCode == REQ_IMPORT_TSV) {
                if (!importing.compareAndSet(false, true)) {
                    message("A restore is already in progress");
                    return;
                }
                File candidate = new File(getFilesDir(), "habits_v2.import");
                try (InputStream in = getContentResolver().openInputStream(uri);
                     OutputStream out = new FileOutputStream(candidate)) {
                    if (in == null) throw new java.io.IOException("Could not open input stream");
                    copyStream(in, out);
                } catch (Exception e) {
                    finishImport(candidate);
                    message("Could not read backup (32 MB maximum)");
                    return;
                }
                int preview;
                try {
                    preview = HabitStore.run(this, HabitStore.PREVIEW, 0);
                } catch (Throwable t) {
                    finishImport(candidate);
                    message("Could not preview backup");
                    return;
                }
                if (preview == 0) {
                    finishImport(candidate);
                    message("Invalid or incomplete backup. No changes made.");
                    return;
                }
                if (isFinishing() || isDestroyed()) { finishImport(candidate); return; }
                pendingRestoreHabitCount.set(Math.max(0, preview - 1));
            }
        }, "document-io").start();
    }

    private final java.util.concurrent.atomic.AtomicInteger pendingRestoreHabitCount =
            new java.util.concurrent.atomic.AtomicInteger(-1);

    public int consumeRestorePrompt() {
        return pendingRestoreHabitCount.getAndSet(-1);
    }

    public void confirmRestoreBackup() {
        final File candidate = new File(getFilesDir(), "habits_v2.import");
        new Thread(() -> {
            int result = 0;
            try {
                result = HabitStore.run(this, HabitStore.RESTORE, 0);
                if (result > 0) HabitWidget.refresh(getApplicationContext());
            } catch (Throwable ignored) {
            } finally {
                finishImport(candidate);
            }
            message(result == 0 ? "Restore failed" : "Backup restored");
        }, "restore").start();
    }

    public void cancelRestoreBackup() {
        finishImport(new File(getFilesDir(), "habits_v2.import"));
    }

    private static void copyStream(InputStream in, OutputStream out) throws Exception {
        byte[] buf = new byte[8192];
        int len, total = 0;
        while ((len = in.read(buf)) != -1) {
            if ((total += len) > MAX_IMPORT_BYTES) throw new java.io.IOException("Too large");
            out.write(buf, 0, len);
        }
        out.flush();
    }

    // Called from Rust via JNI on check-in tap for a crisp 18ms haptic tick
    public void vibrateTick() {
        int duration = getSharedPreferences("device",0).getInt("tick",18);
        Vibrator v;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            VibratorManager vm = (VibratorManager) getSystemService(Context.VIBRATOR_MANAGER_SERVICE);
            v = vm == null ? null : vm.getDefaultVibrator();
        } else {
            v = (Vibrator) getSystemService(Context.VIBRATOR_SERVICE);
        }
        if (v == null || !v.hasVibrator()) return;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            v.vibrate(VibrationEffect.createOneShot(duration, VibrationEffect.DEFAULT_AMPLITUDE));
        } else {
            v.vibrate(duration);
        }
    }

    // Called from Rust via JNI when a habit with a custom AM/PM time is added/edited
    private final java.util.Set<Integer> currentAlarms = new java.util.HashSet<>();
    private final java.util.List<Integer> waterTimes = new java.util.ArrayList<>();
    private int waterId;
    private String waterTitle;
    public void resetAlarms() {
        currentAlarms.clear();
        waterTimes.clear();
        waterId = 0;
        waterTitle = "";
    }
    public void finishAlarms() {
        ReminderScheduler.reconcile(this, currentAlarms, waterId, waterTitle, waterTimes);
    }
    public void clearReminderMoves() {
        ReminderScheduler.clearMoves(this);
    }

    public String moveHabitReminder(int habitId, int minute) {
        return ReminderScheduler.moveToday(this, habitId, minute);
    }

    public void refreshAlarms() { ReminderScheduler.scheduleAll(this); }

    public void scheduleHabit(int habitId, String title, int hour24, int minute) {
        if (habitId < 0 && habitId >= -1000000000) {
            waterTimes.add(hour24 * 60 + minute);
            waterId = -habitId;
            waterTitle = title;
        } else {
            currentAlarms.add(habitId);
            ReminderScheduler.scheduleHabitReminder(this, habitId, title, hour24, minute);
        }
        if (hasWindowFocus() && (needsNotificationPermission() || needsExactAlarmPrompt())) {
            requestNotificationPermissionDelayed();
        }
    }

    // Called from Rust via JNI when a habit is deleted or its time is set to Any time
    public void cancelHabit(int habitId) {
        ReminderScheduler.cancelHabitReminder(this, habitId);
    }

    // Called from Rust via JNI from the Settings page
    public void setRemindersEnabled(boolean enabled) {
        boolean wasEnabled = ReminderScheduler.isRemindersEnabled(this);
        ReminderScheduler.setRemindersEnabled(this, enabled);
        if (!wasEnabled && enabled && hasWindowFocus()) requestNotificationPermissionDelayed();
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

    public String getLastBackupLabel() {
        SharedPreferences prefs = getSharedPreferences("backup_prefs", Context.MODE_PRIVATE);
        long ms = Math.max(prefs.getLong("last_auto_backup_ms", 0L),
                prefs.getLong("last_manual_backup_ms", 0L));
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

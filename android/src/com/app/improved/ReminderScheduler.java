package com.app.improved;

import android.app.AlarmManager;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.media.AudioAttributes;
import android.net.Uri;
import android.os.Build;
import java.util.Calendar;
import java.util.Map;

public class ReminderScheduler {
    // Bumped ID so Android registers the custom sound immediately on existing installs.
    public static final String CHANNEL_ID = "habit_reminders_v4";
    private static final String OLD_CHANNEL_ID = "habit_reminders_v3";
    private static final String PREFS_NAME = "habit_alarms";
    public static final int REQ_DAILY_SUMMARY = 2000;

    private static final int[] HOURS = {7, 12, 17, 22};
    private static final String[] LABELS = {
        "Morning check-in · Drink 1L (1/4)",
        "Midday check-in · Drink 1L (2/4)",
        "Evening check-in · Drink 1L (3/4)",
        "Night check-in · Drink 1L (4/4)"
    };

    public static Uri getSoundUri(Context ctx) {
        int resId = ctx.getResources().getIdentifier("cute_notification", "raw", ctx.getPackageName());
        if (resId == 0) return null;
        return Uri.parse("android.resource://" + ctx.getPackageName() + "/" + resId);
    }

    public static void ensureChannel(Context ctx) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            NotificationManager nm = (NotificationManager) ctx.getSystemService(Context.NOTIFICATION_SERVICE);
            if (nm != null) {
                try {
                    nm.deleteNotificationChannel("water_reminders");
                    nm.deleteNotificationChannel("habit_reminders_v2");
                    nm.deleteNotificationChannel(OLD_CHANNEL_ID);
                } catch (Exception ignored) {
                }
                NotificationChannel ch = new NotificationChannel(
                    CHANNEL_ID,
                    "Habit & Water Reminders",
                    NotificationManager.IMPORTANCE_HIGH
                );
                ch.setDescription("Daily habit and 4L water reminders");
                Uri sound = getSoundUri(ctx);
                if (sound != null) {
                    AudioAttributes attrs = new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_NOTIFICATION)
                        .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                        .build();
                    ch.setSound(sound, attrs);
                }
                ch.enableVibration(true);
                nm.createNotificationChannel(ch);
            }
        }
    }

    public static boolean isRemindersEnabled(Context ctx) {
        return ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .getBoolean("reminders_enabled", true);
    }

    public static boolean isWaterEnabled(Context ctx) {
        return ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .getBoolean("water_enabled", true);
    }

    /** Configures quiet hours where reminders are silently deferred to the next day. */
    public static void setQuietHours(Context ctx, boolean enabled, int startHour, int endHour) {
        int s = Math.max(0, Math.min(23, startHour));
        int e = Math.max(0, Math.min(23, endHour));
        ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putBoolean("quiet_enabled", enabled)
            .putInt("quiet_start_h", s)
            .putInt("quiet_end_h", e)
            .apply();
    }

    public static boolean isInQuietHours(Context ctx) {
        SharedPreferences prefs = ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
        if (!prefs.getBoolean("quiet_enabled", false)) return false;
        int start = prefs.getInt("quiet_start_h", 22);
        int end = prefs.getInt("quiet_end_h", 6);
        if (start == end) return false;
        int nowH = Calendar.getInstance().get(Calendar.HOUR_OF_DAY);
        if (start < end) {
            return nowH >= start && nowH < end;
        }
        // Overnight span (e.g. 22 -> 6)
        return nowH >= start || nowH < end;
    }

    /** Enables or disables the evening daily summary notification. */
    public static void setDailySummary(Context ctx, boolean enabled, int hour24) {
        int h = Math.max(0, Math.min(23, hour24));
        SharedPreferences prefs = ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
        prefs.edit()
            .putBoolean("summary_enabled", enabled)
            .putInt("summary_hour", h)
            .apply();
        AlarmManager am = (AlarmManager) ctx.getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;
        ensureChannel(ctx);
        if (enabled && prefs.getBoolean("reminders_enabled", true)) {
            scheduleExactDaily(
                ctx, am, REQ_DAILY_SUMMARY,
                "Daily Check-in",
                "Take a moment to review today's habits & mood.",
                h, 0, false
            );
        } else {
            cancelByReqCode(ctx, am, REQ_DAILY_SUMMARY);
        }
    }

    /** Enables or disables the 4 default daily water reminders (persisted in SharedPreferences). */
    public static void setWaterRemindersEnabled(Context ctx, boolean enabled) {
        SharedPreferences prefs = ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
        prefs.edit()
            .putBoolean("water_enabled", enabled)
            .apply();
        AlarmManager am = (AlarmManager) ctx.getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;
        ensureChannel(ctx);
        boolean globalEnabled = prefs.getBoolean("reminders_enabled", true);
        for (int i = 0; i < HOURS.length; i++) {
            if (enabled && globalEnabled) {
                scheduleExactDaily(ctx, am, 1000 + i, "Drink Water 4L", LABELS[i], HOURS[i], 0, false);
            } else {
                cancelByReqCode(ctx, am, 1000 + i);
            }
        }
    }

    /** Enables or disables all reminders globally (persisted in SharedPreferences). */
    public static void setRemindersEnabled(Context ctx, boolean enabled) {
        ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putBoolean("reminders_enabled", enabled)
            .apply();
        if (enabled) {
            scheduleAll(ctx);
        } else {
            AlarmManager am = (AlarmManager) ctx.getSystemService(Context.ALARM_SERVICE);
            if (am == null) return;
            for (int i = 0; i < HOURS.length; i++) {
                cancelByReqCode(ctx, am, 1000 + i);
            }
            cancelByReqCode(ctx, am, REQ_DAILY_SUMMARY);
            SharedPreferences prefs = ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
            for (String key : prefs.getAll().keySet()) {
                try {
                    int id = Integer.parseInt(key);
                    cancelByReqCode(ctx, am, 5000 + id);
                } catch (NumberFormatException ignored) {
                }
            }
        }
    }

    private static void cancelByReqCode(Context ctx, AlarmManager am, int reqCode) {
        Intent intent = new Intent(ctx, ReminderReceiver.class);
        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        PendingIntent pi = PendingIntent.getBroadcast(ctx, reqCode, intent, flags);
        am.cancel(pi);
    }

    /** Re-schedules both default water reminders and every persisted custom habit alarm. */
    public static void scheduleAll(Context ctx) {
        SharedPreferences prefs = ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
        if (!prefs.getBoolean("reminders_enabled", true)) return;

        ensureChannel(ctx);
        AlarmManager am = (AlarmManager) ctx.getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;

        if (prefs.getBoolean("water_enabled", true)) {
            for (int i = 0; i < HOURS.length; i++) {
                scheduleExactDaily(ctx, am, 1000 + i, "Drink Water 4L", LABELS[i], HOURS[i], 0, false);
            }
        }
        if (prefs.getBoolean("summary_enabled", false)) {
            int sumH = prefs.getInt("summary_hour", 21);
            scheduleExactDaily(
                ctx, am, REQ_DAILY_SUMMARY,
                "Daily Check-in",
                "Take a moment to review today's habits & mood.",
                sumH, 0, false
            );
        }

        // Restore all custom habit alarms persisted in SharedPreferences (survives reboot!)
        for (Map.Entry<String, ?> entry : prefs.getAll().entrySet()) {
            Object val = entry.getValue();
            if (!(val instanceof String)) continue;
            String raw = (String) val;
            int id;
            try {
                id = Integer.parseInt(entry.getKey());
            } catch (NumberFormatException ignored) {
                continue;
            }
            String[] parts = raw.split("\t", 3);
            if (parts.length < 3) continue;
            try {
                int hour24 = Integer.parseInt(parts[0]);
                int minute = Integer.parseInt(parts[1]);
                String title = parts[2];
                scheduleExactDaily(ctx, am, 5000 + id, title, "Time for your habit check-in!", hour24, minute, false);
            } catch (NumberFormatException ignored) {
            }
        }
    }

    public static void scheduleHabitReminder(Context ctx, int habitId, String title, int hour24, int minute) {
        ensureChannel(ctx);
        AlarmManager am = (AlarmManager) ctx.getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;

        String cleanTitle = title == null ? "Habit Reminder" : title.replace('\t', ' ').replace('\n', ' ');
        int h = Math.max(0, Math.min(23, hour24));
        int m = Math.max(0, Math.min(59, minute));

        // Persist so BootReceiver restores this exact alarm after restart
        SharedPreferences prefs = ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
        prefs.edit()
            .putString(String.valueOf(habitId), h + "\t" + m + "\t" + cleanTitle)
            .apply();

        if (prefs.getBoolean("reminders_enabled", true)) {
            scheduleExactDaily(ctx, am, 5000 + habitId, cleanTitle, "Time for your habit check-in!", h, m, false);
        } else {
            cancelByReqCode(ctx, am, 5000 + habitId);
        }
    }

    public static void cancelHabitReminder(Context ctx, int habitId) {
        ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .remove(String.valueOf(habitId))
            .apply();

        AlarmManager am = (AlarmManager) ctx.getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;
        Intent intent = new Intent(ctx, ReminderReceiver.class);
        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        PendingIntent pi = PendingIntent.getBroadcast(ctx, 5000 + habitId, intent, flags);
        am.cancel(pi);
    }

    /** Called from ReminderReceiver after firing to queue tomorrow's exact alarm. */
    public static void scheduleNextDay(
            Context ctx, int reqCode, String title, String body, int hour24, int minute) {
        AlarmManager am = (AlarmManager) ctx.getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;
        scheduleExactDaily(ctx, am, reqCode, title, body, hour24, minute, true);
    }

    private static void scheduleExactDaily(
            Context ctx, AlarmManager am, int reqCode,
            String title, String body, int hour24, int minute, boolean forceTomorrow) {
        Intent intent = new Intent(ctx, ReminderReceiver.class);
        intent.putExtra("title", title);
        intent.putExtra("body", body);
        intent.putExtra("id", reqCode);
        intent.putExtra("hour24", hour24);
        intent.putExtra("minute", minute);

        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        PendingIntent pi = PendingIntent.getBroadcast(ctx, reqCode, intent, flags);

        Calendar cal = Calendar.getInstance();
        cal.set(Calendar.HOUR_OF_DAY, hour24);
        cal.set(Calendar.MINUTE, minute);
        cal.set(Calendar.SECOND, 0);
        cal.set(Calendar.MILLISECOND, 0);
        if (forceTomorrow || cal.getTimeInMillis() <= System.currentTimeMillis()) {
            cal.add(Calendar.DAY_OF_YEAR, 1);
        }

        long triggerAt = cal.getTimeInMillis();
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, triggerAt, pi);
        } else {
            am.set(AlarmManager.RTC_WAKEUP, triggerAt, pi);
        }
    }
}

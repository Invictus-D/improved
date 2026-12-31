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
    static int habitForCode(int code) { int slot = code - 5000; return Math.abs(slot) > 1000000000 ? Math.abs(slot) - 1000000000 : slot; }
    // Bumped ID so Android registers the custom sound immediately on existing installs.
    public static final String CHANNEL_ID = "habit_reminders_v4";
    private static final String OLD_CHANNEL_ID = "habit_reminders_v3";
    private static final String PREFS_NAME = "habit_alarms";
    public static final int REQ_DAILY_SUMMARY = 2000;

    // Fallback for schedules created before water times became editable.
    private static final int[] DEFAULT_MINUTES = {420, 720, 1020, 1320};
    static boolean isWaterCode(int code) { return code >= 1000 && code < 1026; }
    private static int waterCount(SharedPreferences prefs) {
        return prefs.getInt("water_count",DEFAULT_MINUTES.length);
    }
    private static int waterMinute(SharedPreferences prefs,int index) {
        return prefs.getInt("water_slot_"+index,index<DEFAULT_MINUTES.length ? DEFAULT_MINUTES[index] : -1);
    }
    static boolean matchesWaterTime(Context ctx,int code,int hour,int minute) {
        SharedPreferences prefs=ctx.getSharedPreferences(PREFS_NAME,Context.MODE_PRIVATE);
        return !isWaterCode(code) || (code-1000<waterCount(prefs) &&
                waterMinute(prefs,code-1000)==hour*60+minute);
    }
    private static void scheduleWater(Context ctx,AlarmManager am,SharedPreferences prefs) {
        boolean active=prefs.getBoolean("water_enabled",true) && prefs.getBoolean("reminders_enabled",true)
                && prefs.getInt("water_id",0)>0;
        for (int i=0;i<waterCount(prefs);i++) {
            int minute=waterMinute(prefs,i);
            if (active && minute>=0 && minute<1440) {
                scheduleDaily(ctx,am,1000+i,prefs.getString("water_title","Water"),
                        "Time for a water check-in",minute/60,minute%60,false);
            } else cancelByReqCode(ctx,am,1000+i);
        }
    }

    public static Uri getSoundUri(Context ctx) {
        int resId = ctx.getResources().getIdentifier("cute_notification", "raw", ctx.getPackageName());
        if (resId == 0) return null;
        return Uri.parse("android.resource://" + ctx.getPackageName() + "/" + resId);
    }

    public static void ensureChannel(Context ctx) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            NotificationManager nm = (NotificationManager) ctx.getSystemService(Context.NOTIFICATION_SERVICE);
            if (nm != null) {
                if (nm.getNotificationChannel(CHANNEL_ID) != null) return;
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
                ch.setDescription("Daily habit and water reminders");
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
    public static synchronized void setQuietHours(Context ctx, boolean enabled, int startHour, int endHour) {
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
        return isQuietHour(prefs, Calendar.getInstance().get(Calendar.HOUR_OF_DAY));
    }

    private static boolean isQuietHour(SharedPreferences prefs, int hour) {
        if (!prefs.getBoolean("quiet_enabled", false)) return false;
        int start = prefs.getInt("quiet_start_h", 22);
        int end = prefs.getInt("quiet_end_h", 6);
        if (start == end) return false;
        if (start < end) {
            return hour >= start && hour < end;
        }
        // Overnight span (e.g. 22 -> 6)
        return hour >= start || hour < end;
    }

    /** Enables or disables the evening daily summary notification. */
    public static synchronized void setDailySummary(Context ctx, boolean enabled, int hour24) {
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
            scheduleDaily(
                ctx, am, REQ_DAILY_SUMMARY,
                "Daily Check-in",
                "Take a moment to review today's habits & mood.",
                h, 0, false
            );
        } else {
            cancelByReqCode(ctx, am, REQ_DAILY_SUMMARY);
        }
    }

    /** Enables or disables the configured water reminders (persisted in SharedPreferences). */
    public static synchronized void setWaterRemindersEnabled(Context ctx, boolean enabled) {
        SharedPreferences prefs = ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
        prefs.edit()
            .putBoolean("water_enabled", enabled)
            .apply();
        AlarmManager am = (AlarmManager) ctx.getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;
        ensureChannel(ctx);
        scheduleWater(ctx,am,prefs);
    }

    /** Enables or disables all reminders globally (persisted in SharedPreferences). */
    public static synchronized void setRemindersEnabled(Context ctx, boolean enabled) {
        SharedPreferences prefs = ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
        prefs.edit()
            .putBoolean("reminders_enabled", enabled)
            .apply();
        if (enabled) {
            scheduleAll(ctx);
        } else {
            AlarmManager am = (AlarmManager) ctx.getSystemService(Context.ALARM_SERVICE);
            if (am == null) return;
            int wc = waterCount(prefs);
            for (int i = 0; i < wc; i++) {
                cancelByReqCode(ctx, am, 1000 + i);
            }
            cancelByReqCode(ctx, am, REQ_DAILY_SUMMARY);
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
        int flags = PendingIntent.FLAG_NO_CREATE;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        PendingIntent pi = PendingIntent.getBroadcast(ctx, reqCode, intent, flags);
        if (pi != null) {
            am.cancel(pi);
            pi.cancel();
        }
        intent.setAction("com.app.improved.SNOOZED");
        PendingIntent snoozePi = PendingIntent.getBroadcast(ctx, reqCode, intent, flags);
        if (snoozePi != null) {
            am.cancel(snoozePi);
            snoozePi.cancel();
        }
        NotificationManager nm = ctx.getSystemService(NotificationManager.class);
        if (nm != null) nm.cancel(reqCode);
    }

    /** Re-schedules both default water reminders and every persisted custom habit alarm. */
    public static synchronized void scheduleAll(Context ctx) {
        SharedPreferences prefs = ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
        if (!prefs.getBoolean("reminders_enabled", true)) return;

        ensureChannel(ctx);
        AlarmManager am = (AlarmManager) ctx.getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;

        if (isWaterEnabled(ctx)) {
            scheduleWater(ctx, am, prefs);
        } else {
            for (int i = 0; i < waterCount(prefs); i++) {
                cancelByReqCode(ctx, am, 1000 + i);
            }
        }
        if (prefs.getBoolean("summary_enabled", false)) {
            int sumH = prefs.getInt("summary_hour", 21);
            scheduleDaily(
                ctx, am, REQ_DAILY_SUMMARY,
                "Daily Check-in",
                "Take a moment to review today's habits & mood.",
                sumH, 0, false
            );
        } else {
            cancelByReqCode(ctx, am, REQ_DAILY_SUMMARY);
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
                scheduleDaily(ctx, am, 5000 + id, title, "Time for your habit check-in!", hour24, minute, false);
            } catch (NumberFormatException ignored) {
            }
        }
    }

    public static synchronized void scheduleHabitReminder(Context ctx, int habitId, String title, int hour24, int minute) {
        ensureChannel(ctx);
        AlarmManager am = (AlarmManager) ctx.getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;

        String cleanTitle = title == null ? "Habit Reminder" : title.replace('\t', ' ').replace('\n', ' ');
        int h = Math.max(0, Math.min(23, hour24));
        int m = Math.max(0, Math.min(59, minute));
        int moveKey = Math.abs(habitId) > 1000000000 ? Math.abs(habitId) - 1000000000 : habitId;

        // Persist so BootReceiver restores this exact alarm after restart
        SharedPreferences prefs = ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
        String old = prefs.getString(String.valueOf(habitId), null);
        SharedPreferences.Editor editor = prefs.edit()
            .putString(String.valueOf(habitId), h + "\t" + m + "\t" + cleanTitle);
        if (old != null && !old.equals(h + "\t" + m + "\t" + cleanTitle)) {
            cancelByReqCode(ctx, am, 5000 + habitId);
            editor.remove("move_" + moveKey);
        }
        editor.apply();

        if (prefs.getBoolean("reminders_enabled", true)) {
            scheduleDaily(ctx, am, 5000 + habitId, cleanTitle, "Time for your habit check-in!", h, m, false);
        } else {
            cancelByReqCode(ctx, am, 5000 + habitId);
        }
    }

    public static synchronized void cancelHabitReminder(Context ctx, int habitId) {
        int moveKey = Math.abs(habitId) > 1000000000 ? Math.abs(habitId) - 1000000000 : habitId;
        ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .remove(String.valueOf(habitId))
            .remove("move_" + moveKey)
            .apply();

        AlarmManager am = (AlarmManager) ctx.getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;
        cancelByReqCode(ctx, am, 5000 + habitId);
    }

    static boolean isCurrent(Context ctx, int code, int key, String title) {
        SharedPreferences prefs = ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
        if (code == REQ_DAILY_SUMMARY) return prefs.getBoolean("summary_enabled", false);
        if (key <= 0 || title == null) return false;
        if (isWaterCode(code)) {
            return code-1000 < waterCount(prefs) && isWaterEnabled(ctx) && key == prefs.getInt("water_id", 0)
                    && title.equals(prefs.getString("water_title", ""));
        }
        String value = prefs.getString(String.valueOf(code - 5000), null);
        return key == habitForCode(code) && value != null && value.endsWith("\t" + title);
    }

    static synchronized void reconcile(Context ctx, java.util.Set<Integer> keep, int waterId, String waterTitle, java.util.List<Integer> times) {
        SharedPreferences prefs = ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
        for (String name : prefs.getAll().keySet()) {
            try {
                int id = Integer.parseInt(name);
                if (!keep.contains(id)) cancelHabitReminder(ctx, id);
            } catch (NumberFormatException ignored) { }
        }
        AlarmManager am = ctx.getSystemService(AlarmManager.class);
        String safeWaterTitle = waterTitle == null ? "" : waterTitle;
        int prevWaterId = prefs.getInt("water_id", 0);
        boolean changed = waterId != prevWaterId || !safeWaterTitle.equals(prefs.getString("water_title", ""));
        boolean timesChanged = times.size() != waterCount(prefs);
        for (int i = 0; !timesChanged && i < times.size(); i++) {
            if (times.get(i) != waterMinute(prefs, i)) timesChanged = true;
        }
        SharedPreferences.Editor edit = prefs.edit().putInt("water_id", waterId)
                .putString("water_title", safeWaterTitle).putInt("water_count", times.size());
        if (changed || timesChanged) {
            if (prevWaterId > 0) edit.remove("move_" + prevWaterId);
            if (waterId > 0) edit.remove("move_" + waterId);
        }
        for (int i = 0; i < waterCount(prefs); i++) {
            if (am != null && (changed || i >= times.size() || times.get(i) != waterMinute(prefs, i))) {
                cancelByReqCode(ctx, am, 1000 + i);
            }
            if (i >= times.size()) edit.remove("water_slot_" + i);
        }
        for (int i = 0; i < times.size(); i++) edit.putInt("water_slot_" + i, times.get(i));
        edit.apply();
        if (am != null) {
            if (isWaterEnabled(ctx)) {
                scheduleWater(ctx, am, prefs);
            } else {
                for (int i = 0; i < times.size(); i++) cancelByReqCode(ctx, am, 1000 + i);
            }
        }
    }

    // A move belongs to one reminder slot on one local calendar date.
    private static final class Move {
        final int code;
        final int minute;
        Move(int code, int minute) { this.code = code; this.minute = minute; }
    }

    static synchronized void clearMoves(Context context) {
        SharedPreferences prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
        SharedPreferences.Editor edit = prefs.edit();
        for (String key : prefs.getAll().keySet()) {
            if (key.startsWith("move_")) edit.remove(key);
        }
        edit.apply();
    }

    private static Move currentMove(SharedPreferences prefs, int key) {
        String encoded = prefs.getString("move_" + key, "");
        String[] fields = encoded.split(":");
        if (fields.length != 3) return null;
        try {
            if (Long.parseLong(fields[0]) == HabitStore.today()) {
                return new Move(Integer.parseInt(fields[1]), Integer.parseInt(fields[2]));
            }
            prefs.edit().remove("move_" + key).apply();
        } catch (NumberFormatException ignored) {
            prefs.edit().remove("move_" + key).apply();
        }
        return null;
    }

    private static int nowMinute() {
        Calendar now = Calendar.getInstance();
        return now.get(Calendar.HOUR_OF_DAY) * 60 + now.get(Calendar.MINUTE);
    }

    static synchronized String moveToday(Context context, int key, int minute) {
        SharedPreferences prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
        if (minute <= nowMinute() || minute >= 1440) return "Choose a later time today.";
        if (!isRemindersEnabled(context)) return "Habit reminders are off.";
        if (isQuietHour(prefs, minute / 60)) return "Choose a time outside quiet hours.";
        if (context.getSystemService(AlarmManager.class) == null) return "Alarm scheduling is unavailable.";
        Move existing = currentMove(prefs, key);
        int selectedCode = 0;
        int nextMinute = 1440;
        if (key == prefs.getInt("water_id", 0) && isWaterEnabled(context)) {
            for (int index = 0; index < waterCount(prefs); index++) {
                int code = 1000 + index;
                int scheduled = existing != null && existing.code == code ? existing.minute : waterMinute(prefs, index);
                if (scheduled > nowMinute() && scheduled < nextMinute) {
                    selectedCode = code;
                    nextMinute = scheduled;
                }
            }
        } else {
            for (int slot : new int[]{key, 1000000000 + key, -1000000000 - key}) {
                String raw = prefs.getString(Integer.toString(slot), "");
                String[] parts = raw.split("\t",3);
                if (parts.length != 3) continue;
                int code = 5000 + slot;
                try {
                    int scheduled = existing != null && existing.code == code ? existing.minute
                            : Integer.parseInt(parts[0])*60 + Integer.parseInt(parts[1]);
                    if (scheduled > nowMinute() && scheduled < nextMinute) {
                        selectedCode = code;
                        nextMinute = scheduled;
                    }
                } catch (NumberFormatException ignored) { }
            }
        }
        if (selectedCode == 0) return "There is no upcoming reminder today.";
        if (existing != null && existing.minute > nowMinute()
                && isCurrent(context, existing.code, key, reminderTitle(prefs, existing.code))) {
            selectedCode = existing.code;
        }
        prefs.edit().putString("move_" + key, HabitStore.today() + ":" + selectedCode + ":" + minute).apply();
        scheduleAll(context);
        return "";
    }

    private static String reminderTitle(SharedPreferences prefs, int code) {
        if (isWaterCode(code)) return prefs.getString("water_title", "");
        String[] raw = prefs.getString(Integer.toString(code - 5000), "").split("\t", 3);
        return raw.length == 3 ? raw[2] : "";
    }

    static boolean matchesScheduledTime(Context context, int code, int key, Intent intent) {
        SharedPreferences prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
        int hour = intent.getIntExtra("hour24", -1);
        int minute = intent.getIntExtra("minute", 0);
        if (!matchesWaterTime(context, code, hour, minute)) return false;
        if (code >= 5000 || code < 0) {
            String raw = prefs.getString(Integer.toString(code - 5000), "");
            if (!raw.startsWith(hour + "\t" + minute + "\t")) return false;
        }
        long today = HabitStore.today();
        long movedDay = intent.getLongExtra("moved_day", -1);
        if (movedDay != -1 && movedDay != today) return false;
        Move move = currentMove(prefs, key);
        int applied = intent.getIntExtra("moved_minute", -1);
        return move != null && move.code == code ? applied == move.minute : applied == -1;
    }

    /** Called from ReminderReceiver after firing to queue the next alarm. */
    public static void scheduleNextDay(
            Context ctx, int reqCode, String title, String body, int hour24, int minute) {
        AlarmManager am = (AlarmManager) ctx.getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;
        scheduleDaily(ctx, am, reqCode, title, body, hour24, minute, true);
    }

    private static void scheduleDaily(
            Context ctx, AlarmManager am, int reqCode,
            String title, String body, int hour24, int minute, boolean forceTomorrow) {
        Intent intent = new Intent(ctx, ReminderReceiver.class);
        intent.putExtra("title", title);
        intent.putExtra("body", body);
        intent.putExtra("id", reqCode);
        int key = reqCode == REQ_DAILY_SUMMARY ? 0
                : (reqCode >= 5000 || reqCode < 0 ? habitForCode(reqCode)
                    : ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE).getInt("water_id", 0));
        intent.putExtra("habitId", key);
        intent.putExtra("hour24", hour24);
        intent.putExtra("minute", minute);

        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        Calendar cal = Calendar.getInstance();
        cal.set(Calendar.SECOND, 0);
        cal.set(Calendar.MILLISECOND, 0);
        SharedPreferences prefs = ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
        Move move = forceTomorrow || reqCode == REQ_DAILY_SUMMARY ? null : currentMove(prefs, key);
        int scheduledMinute = move != null && move.code == reqCode ? move.minute : hour24 * 60 + minute;
        cal.set(Calendar.HOUR_OF_DAY, scheduledMinute / 60);
        cal.set(Calendar.MINUTE, scheduledMinute % 60);
        if (forceTomorrow || cal.getTimeInMillis() <= System.currentTimeMillis()) {
            cal.set(Calendar.HOUR_OF_DAY, hour24);
            cal.set(Calendar.MINUTE, minute);
            cal.add(Calendar.DAY_OF_YEAR, 1);
        } else if (move != null && move.code == reqCode) {
            intent.putExtra("moved_day", HabitStore.today());
            intent.putExtra("moved_minute", move.minute);
        }
        PendingIntent pi = PendingIntent.getBroadcast(ctx, reqCode, intent, flags);
        long triggerAt = cal.getTimeInMillis();
        scheduleExact(am, triggerAt, pi);
    }

    static void scheduleExact(AlarmManager am, long triggerAt, PendingIntent pi) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            if (am.canScheduleExactAlarms()) {
                am.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, triggerAt, pi);
            } else {
                am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, triggerAt, pi);
            }
        } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            am.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, triggerAt, pi);
        } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.KITKAT) {
            am.setExact(AlarmManager.RTC_WAKEUP, triggerAt, pi);
        } else {
            am.set(AlarmManager.RTC_WAKEUP, triggerAt, pi);
        }
    }
}

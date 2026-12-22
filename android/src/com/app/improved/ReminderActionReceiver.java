package com.app.improved;

import android.app.AlarmManager;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import android.widget.Toast;

public class ReminderActionReceiver extends BroadcastReceiver {
    public static final String ACTION_MARK_DONE = "com.app.improved.ACTION_MARK_DONE";
    public static final String ACTION_SNOOZE_15M = "com.app.improved.ACTION_SNOOZE_15M";


    @Override
    public void onReceive(Context context, Intent intent) {
        if (MainActivity.locked(context)) return;
        if (intent == null || intent.getAction() == null) return;
        long day = intent.getLongExtra("issued_day", -1);
        if (day != HabitStore.today()) return;
        String action = intent.getAction();
        int notifId = intent.getIntExtra("id", 1000);
        String title = intent.getStringExtra("title");
        String body = intent.getStringExtra("body");
        if (title == null) title = "Habit Reminder";
        if (body == null) body = "Time for your habit check-in!";

        NotificationManager nm = (NotificationManager) context.getSystemService(Context.NOTIFICATION_SERVICE);
        if (nm != null) {
            nm.cancel(notifId);
        }

        int key = intent.getIntExtra("habitId", 0);
        if (!ReminderScheduler.isRemindersEnabled(context)
                || !ReminderScheduler.isCurrent(context, notifId, key, title)) return;

        if (ACTION_SNOOZE_15M.equals(action)) {
            scheduleSnooze15m(context, notifId, title, body, key);
            Toast.makeText(context, "Snoozed for 15 min", Toast.LENGTH_SHORT).show();
        } else if (ACTION_MARK_DONE.equals(action)) {
            PendingResult pending = goAsync();
            new Thread(() -> {
                try {
                    boolean updated = HabitStore.runForDay(context, HabitStore.COMPLETE, key, day) > 0;
                    if (updated) HabitWidget.refreshSync(context);
                    new android.os.Handler(android.os.Looper.getMainLooper()).post(() ->
                        Toast.makeText(context, updated ? "Progress saved" : "No progress changed", Toast.LENGTH_SHORT).show());
                } finally {
                    pending.finish();
                }
            }, "habit-check-in").start();
        }
    }

    private static void scheduleSnooze15m(Context ctx, int notifId, String title, String body, int habitId) {
        AlarmManager am = (AlarmManager) ctx.getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;
        Intent next = new Intent(ctx, ReminderReceiver.class);
        next.putExtra("title", title);
        next.putExtra("body", body);
        next.putExtra("id", notifId);
        next.putExtra("habitId", habitId);
        next.setAction("com.app.improved.SNOOZED");
        next.putExtra("hour24", -1); // one-shot snooze; don't reschedule tomorrow
        next.putExtra("minute", 0);
        next.putExtra("is_snooze", true);
        next.putExtra("issued_day", HabitStore.today());

        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        int snoozeReq = notifId;
        PendingIntent pi = PendingIntent.getBroadcast(ctx, snoozeReq, next, flags);
        long triggerAt = System.currentTimeMillis() + (15L * 60L * 1000L);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, triggerAt, pi);
        } else {
            am.set(AlarmManager.RTC_WAKEUP, triggerAt, pi);
        }
    }

}

package com.app.improved;

import android.app.Notification;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;

public class ReminderReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        if (intent == null) return;
        PendingResult pending = goAsync();
        new Thread(() -> {
            try { deliver(context, intent); }
            finally { pending.finish(); }
        }, "habit-reminder").start();
    }

    private void deliver(Context context, Intent intent) {
        int notifId = intent.getIntExtra("id", 1000);
        if (!ReminderScheduler.isRemindersEnabled(context)) return;
        if (ReminderScheduler.isWaterCode(notifId) && !ReminderScheduler.isWaterEnabled(context)) return;

        ReminderScheduler.ensureChannel(context);

        String title = intent.getStringExtra("title");
        String body = intent.getStringExtra("body");
        int hour24 = intent.getIntExtra("hour24", -1);
        int minute = intent.getIntExtra("minute", 0);
        if (title == null) title = "Drink Water 4L";
        if (body == null) body = "Time to hydrate — tap to update your progress.";

        boolean isSnooze = intent.getBooleanExtra("is_snooze", false);
        if (isSnooze && intent.getLongExtra("issued_day", -1) != HabitStore.today()) return;
        boolean quiet = ReminderScheduler.isInQuietHours(context);
        int key = intent.getIntExtra("habitId", 0);
        boolean summary = notifId == ReminderScheduler.REQ_DAILY_SUMMARY;
        if (!ReminderScheduler.isCurrent(context, notifId, key, title)) return;
        if (!isSnooze && !ReminderScheduler.matchesScheduledTime(context, notifId, key, intent)) {
            long movedDay = intent.getLongExtra("moved_day", -1);
            if (movedDay != -1 && movedDay < HabitStore.today()) ReminderScheduler.scheduleAll(context);
            return;
        }
        boolean permitted = Build.VERSION.SDK_INT < 33 || context.checkSelfPermission(
                android.Manifest.permission.POST_NOTIFICATIONS) == android.content.pm.PackageManager.PERMISSION_GRANTED;
        if (!quiet && permitted && (summary || HabitStore.run(context, HabitStore.DUE, key) > 0)) {
            Intent launch = new Intent(context, MainActivity.class);
            launch.setFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP);
            int flags = PendingIntent.FLAG_UPDATE_CURRENT;
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
                flags |= PendingIntent.FLAG_IMMUTABLE;
            }
            PendingIntent contentIntent = PendingIntent.getActivity(context, notifId, launch, flags);

            Notification.Builder builder;
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                builder = new Notification.Builder(context, ReminderScheduler.CHANNEL_ID);
            } else {
                builder = new Notification.Builder(context);
                Uri sound = ReminderScheduler.getSoundUri(context);
                if (sound != null) builder.setSound(sound);
            }

            int smallIcon = context.getResources().getIdentifier(
                    "ic_launcher_monochrome", "mipmap", context.getPackageName());
            if (smallIcon == 0) {
                smallIcon = android.R.drawable.ic_dialog_info;
            }
            boolean locked = MainActivity.locked(context);
            builder.setSmallIcon(smallIcon)
                   .setContentTitle(locked ? "Improved" : title)
                   .setContentText(locked ? "Open to check in" : body)
                   .setContentIntent(contentIntent)
                   .setAutoCancel(true);

            if (!locked) {
            // Attach quick actions (Mark Done + Snooze 15m) for habit & water reminders
            if (notifId != ReminderScheduler.REQ_DAILY_SUMMARY) {
                Intent doneIntent = new Intent(context, ReminderActionReceiver.class);
                doneIntent.setAction(ReminderActionReceiver.ACTION_MARK_DONE);
                doneIntent.putExtra("habitId", key);
                doneIntent.putExtra("issued_day", HabitStore.today());
                doneIntent.putExtra("id", notifId);
                doneIntent.putExtra("title", title);
                doneIntent.putExtra("body", body);
                PendingIntent donePi = PendingIntent.getBroadcast(
                        context, notifId, doneIntent, flags);
                builder.addAction(new Notification.Action.Builder(
                        null, ReminderScheduler.isWaterCode(notifId) ? "+250 ml" : "Mark Done", donePi).build());
            }
            Intent snoozeIntent = new Intent(context, ReminderActionReceiver.class);
            snoozeIntent.setAction(ReminderActionReceiver.ACTION_SNOOZE_15M);
            snoozeIntent.putExtra("habitId", key);
            snoozeIntent.putExtra("issued_day", HabitStore.today());
            snoozeIntent.putExtra("id", notifId);
            snoozeIntent.putExtra("title", title);
            snoozeIntent.putExtra("body", body);
            PendingIntent snoozePi = PendingIntent.getBroadcast(
                    context, notifId, snoozeIntent, flags);
            builder.addAction(new Notification.Action.Builder(
                    null, "Snooze 15m", snoozePi).build());

            }
            NotificationManager nm = (NotificationManager) context.getSystemService(Context.NOTIFICATION_SERVICE);
            if (nm != null) {
                // Cancel any lingering previous-day notification with the same ID so sound/vibration fire fresh.
                nm.cancel(notifId);
                try { nm.notify(notifId, builder.build()); } catch (SecurityException denied) { /* Permission changed during delivery. */ }
            }
        }

        // Queue tomorrow's alarm even if today was silenced by quiet hours
        if (hour24 >= 0 && hour24 <= 23 && ReminderScheduler.isRemindersEnabled(context)
                && ReminderScheduler.matchesScheduledTime(context, notifId, key, intent)
                && ReminderScheduler.isCurrent(context, notifId, key, title)) {
            ReminderScheduler.scheduleNextDay(context, notifId, title, body, hour24, minute);
        }
    }
}

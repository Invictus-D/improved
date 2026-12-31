package com.app.improved;

import android.app.AlarmManager;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.os.Build;

public class BootReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        if (intent == null || intent.getAction() == null) return;
        String action = intent.getAction();
        boolean exactChanged = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
                && AlarmManager.ACTION_SCHEDULE_EXACT_ALARM_PERMISSION_STATE_CHANGED.equals(action);
        if (Intent.ACTION_BOOT_COMPLETED.equals(action)
                || Intent.ACTION_MY_PACKAGE_REPLACED.equals(action)
                || Intent.ACTION_TIME_CHANGED.equals(action)
                || Intent.ACTION_TIMEZONE_CHANGED.equals(action)
                || exactChanged) {
            final Context appCtx = context.getApplicationContext();
            final PendingResult pending = goAsync();
            new Thread(() -> {
                try {
                    ReminderScheduler.scheduleAll(appCtx);
                    HabitWidget.refreshSync(appCtx);
                } finally {
                    pending.finish();
                }
            }, "boot-reschedule").start();
        }
    }
}

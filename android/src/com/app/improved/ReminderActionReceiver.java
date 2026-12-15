package com.app.improved;

import android.app.AlarmManager;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import android.widget.Toast;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.TimeZone;

public class ReminderActionReceiver extends BroadcastReceiver {
    public static final String ACTION_MARK_DONE = "com.app.improved.ACTION_MARK_DONE";
    public static final String ACTION_SNOOZE_15M = "com.app.improved.ACTION_SNOOZE_15M";
    private static final String DATA_FILE = "habits_v2.tsv";

    @Override
    public void onReceive(Context context, Intent intent) {
        if (intent == null || intent.getAction() == null) return;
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

        if (ACTION_SNOOZE_15M.equals(action)) {
            scheduleSnooze15m(context, notifId, title, body);
            Toast.makeText(context, "Snoozed for 15 min", Toast.LENGTH_SHORT).show();
        } else if (ACTION_MARK_DONE.equals(action)) {
            boolean updated = markHabitDoneInTsv(context, notifId);
            if (updated) {
                Toast.makeText(context, "Marked done!", Toast.LENGTH_SHORT).show();
            }
        }
    }

    private static void scheduleSnooze15m(Context ctx, int notifId, String title, String body) {
        AlarmManager am = (AlarmManager) ctx.getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;
        Intent next = new Intent(ctx, ReminderReceiver.class);
        next.putExtra("title", title);
        next.putExtra("body", body);
        next.putExtra("id", notifId);
        next.putExtra("hour24", -1); // one-shot snooze; don't reschedule tomorrow
        next.putExtra("minute", 0);
        next.putExtra("is_snooze", true);

        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        int snoozeReq = 20000 + (Math.abs(notifId) % 10000);
        PendingIntent pi = PendingIntent.getBroadcast(ctx, snoozeReq, next, flags);
        long triggerAt = System.currentTimeMillis() + (15L * 60L * 1000L);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, triggerAt, pi);
        } else {
            am.set(AlarmManager.RTC_WAKEUP, triggerAt, pi);
        }
    }

    private static long localEpochDay() {
        long nowMs = System.currentTimeMillis();
        long offsetSecs = TimeZone.getDefault().getOffset(nowMs) / 1000L;
        long nowSecs = nowMs / 1000L;
        return Math.floorDiv(nowSecs + offsetSecs, 86_400L);
    }

    private static boolean markHabitDoneInTsv(Context ctx, int notifId) {
        if (notifId == ReminderScheduler.REQ_DAILY_SUMMARY || notifId >= 9999) {
            return false;
        }
        int targetId = (notifId >= 5000 && notifId < 10000) ? (notifId - 5000) : -1;
        boolean isWater = (notifId >= 1000 && notifId <= 1003);

        File file = new File(ctx.getFilesDir(), DATA_FILE);
        if (!file.exists()) return false;

        try {
            String content;
            try (InputStream in = new FileInputStream(file);
                 ByteArrayOutputStream baos = new ByteArrayOutputStream()) {
                byte[] buf = new byte[4096];
                int n;
                while ((n = in.read(buf)) != -1) {
                    baos.write(buf, 0, n);
                }
                content = new String(baos.toByteArray(), StandardCharsets.UTF_8);
            }

            long today = localEpochDay();
            String todayKey = today + ":";
            String[] lines = content.split("\n", -1);
            boolean modified = false;

            for (int i = 0; i < lines.length; i++) {
                String line = lines[i];
                if (line.isEmpty() || line.startsWith("#")) continue;
                String[] f = line.split("\t", -1);
                if (f.length < 9) continue;

                int id;
                int target;
                try {
                    id = Integer.parseInt(f[0].trim());
                    target = Math.max(1, Integer.parseInt(f[4].trim()));
                } catch (NumberFormatException ignored) {
                    continue;
                }
                String titleLower = f[8].trim().toLowerCase();
                boolean match = (targetId > 0 && id == targetId)
                        || (isWater && (titleLower.equals("drink 4l water") || titleLower.equals("drink water 4l daily")));
                if (!match) continue;

                String hist = f[6];
                int newCount = 1;
                boolean foundDay = false;
                StringBuilder newHist = new StringBuilder();
                if (!hist.isEmpty()) {
                    for (String entry : hist.split(",")) {
                        if (entry.isEmpty()) continue;
                        if (entry.startsWith(todayKey)) {
                            foundDay = true;
                            int cur = 0;
                            try {
                                cur = Integer.parseInt(entry.substring(todayKey.length()));
                            } catch (NumberFormatException ignored) {
                            }
                            newCount = isWater ? Math.min(target, cur + 1) : target;
                            if (newHist.length() > 0) newHist.append(',');
                            newHist.append(today).append(':').append(newCount);
                        } else {
                            if (newHist.length() > 0) newHist.append(',');
                            newHist.append(entry);
                        }
                    }
                }
                if (!foundDay) {
                    newCount = isWater ? 1 : target;
                    if (newHist.length() > 0) newHist.append(',');
                    newHist.append(today).append(':').append(newCount);
                }
                f[6] = newHist.toString();
                if (!f[7].isEmpty()) {
                    StringBuilder newSkips = new StringBuilder();
                    String todayStr = String.valueOf(today);
                    for (String sk : f[7].split(",")) {
                        if (sk.isEmpty() || sk.equals(todayStr)) continue;
                        if (newSkips.length() > 0) newSkips.append(',');
                        newSkips.append(sk);
                    }
                    f[7] = newSkips.toString();
                }
                lines[i] = String.join("\t", f);
                modified = true;
                break;
            }

            if (!modified) return false;
            String updated = String.join("\n", lines);
            File tmp = new File(ctx.getFilesDir(), DATA_FILE + ".act.tmp");
            try (OutputStream out = new FileOutputStream(tmp)) {
                out.write(updated.getBytes(StandardCharsets.UTF_8));
                out.flush();
            }
            if (!tmp.renameTo(file)) {
                try (OutputStream out = new FileOutputStream(file)) {
                    out.write(updated.getBytes(StandardCharsets.UTF_8));
                    out.flush();
                }
                tmp.delete();
            }
            return true;
        } catch (Exception ignored) {
            return false;
        }
    }
}

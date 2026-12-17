package com.app.improved;

import android.content.Context;
import java.io.File;
import java.util.TimeZone;

final class HabitStore {
    static { System.loadLibrary("slint_habit_tracker"); }
    static final int PREVIEW = 1, RESTORE = 2, DUE = 3, COMPLETE = 4;
    private static native int transact(String path, long day, int action, int habitId, int minute);

    static native String widget(String path,long day);
    static String summary(Context c,long day) { return widget(new File(c.getFilesDir(),"habits_v2.tsv").getPath(),day); }
    static long today() { long now=System.currentTimeMillis(); return Math.floorDiv(now+TimeZone.getDefault().getOffset(now),86400000L); }
    static int run(Context context, int action, int id) {
        return runForDay(context, action, id, -1);
    }
    static int runForDay(Context context, int action, int id, long expectedDay) {
        long now = System.currentTimeMillis();
        long local = now + TimeZone.getDefault().getOffset(now);
        long day = Math.floorDiv(local, 86400000L);
        if (expectedDay >= 0 && day != expectedDay) return 0;
        File file = new File(context.getFilesDir(), "habits_v2.tsv");
        return transact(file.getPath(), day, action, id, (int)Math.floorMod(local,86400000L)/60000);
    }
}

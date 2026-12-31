package com.app.improved;
import android.app.PendingIntent;
import android.appwidget.*;
import android.content.*;
import android.widget.RemoteViews;
import java.util.concurrent.*;

public class HabitWidget extends AppWidgetProvider {
    private static final ExecutorService queue = Executors.newSingleThreadExecutor();
    private static final String ACTION = "com.app.improved.CHECK";
    public static void refresh(Context c) {
        final Context appCtx = c.getApplicationContext();
        queue.execute(() -> render(appCtx));
    }
    public static void refreshSync(Context c) {
        render(c);
    }
    @Override public void onReceive(Context c, Intent intent) {
        if (intent == null || intent.getAction() == null) return;
        String action = intent.getAction();
        if (!ACTION.equals(action) && !AppWidgetManager.ACTION_APPWIDGET_UPDATE.equals(action)) {
            super.onReceive(c, intent); return;
        }
        PendingResult result = goAsync();
        queue.execute(() -> {
            try {
                int key = intent.getIntExtra("habit", 0);
                long day = intent.getLongExtra("day", -1);
                if (ACTION.equals(action) && key > 0 && !MainActivity.locked(c)
                        && day == HabitStore.today()) {
                    HabitStore.runForDay(c, 5, key, day);
                }
                render(c);
            } finally { result.finish(); }
        });
    }
    private static void render(Context c) {
        AppWidgetManager manager = AppWidgetManager.getInstance(c);
        ComponentName name = new ComponentName(c, HabitWidget.class);
        if (manager == null || manager.getAppWidgetIds(name).length == 0) return;
        String pkg = c.getPackageName();
        RemoteViews view = new RemoteViews(pkg, c.getResources().getIdentifier("habit_tile", "layout", pkg));
        int label = c.getResources().getIdentifier("summary", "id", pkg);
        int button = c.getResources().getIdentifier("checkin", "id", pkg);
        int flags = PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT;
        PendingIntent open = PendingIntent.getActivity(c, 0, new Intent(c, MainActivity.class), flags);
        long day = HabitStore.today();
        String raw = MainActivity.locked(c) ? null : HabitStore.summary(c, day);
        String[] parts = raw == null ? new String[0] : raw.split("\\t", 4);
        int key = 0;
        if (parts.length == 4) {
            try {
                key = Integer.parseInt(parts[0]);
            } catch (NumberFormatException ignored) {
                parts = new String[0];
            }
        }
        view.setTextViewText(label, parts.length == 4 ? parts[1] + "  " + parts[3] : "Improved");
        view.setOnClickPendingIntent(label, open);
        view.setTextViewText(button, key > 0 ? ("true".equals(parts[2]) ? "Add water" : "Check in") : "Open");
        view.setOnClickPendingIntent(button, key == 0 ? open : PendingIntent.getBroadcast(c, key,
                new Intent(c, HabitWidget.class).setAction(ACTION).putExtra("habit", key).putExtra("day", day), flags));
        manager.updateAppWidget(name, view);
    }
}

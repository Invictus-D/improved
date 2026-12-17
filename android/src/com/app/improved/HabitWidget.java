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
        queue.execute(() -> render(c));
    }
    @Override public void onReceive(Context c,Intent intent) {
        if (!ACTION.equals(intent.getAction()) && !AppWidgetManager.ACTION_APPWIDGET_UPDATE.equals(intent.getAction())) {
            super.onReceive(c,intent); return;
        }
        PendingResult result = goAsync();
        queue.execute(() -> {
            try {
                int key = intent.getIntExtra("habit",0);
                if (ACTION.equals(intent.getAction()) && key>0 && !MainActivity.locked(c)
                        && intent.getLongExtra("day",-1)==HabitStore.today()) HabitStore.run(c,5,key);
                render(c);
            } finally { result.finish(); }
        });
    }
    private static void render(Context c) {
        AppWidgetManager manager = AppWidgetManager.getInstance(c);
        ComponentName name = new ComponentName(c,HabitWidget.class);
        if (manager == null || manager.getAppWidgetIds(name).length==0) return;
        String pkg = c.getPackageName();
        RemoteViews view = new RemoteViews(pkg,c.getResources().getIdentifier("habit_tile","layout",pkg));
        int label = c.getResources().getIdentifier("summary","id",pkg);
        int button = c.getResources().getIdentifier("checkin","id",pkg);
        int flags = PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT;
        PendingIntent open = PendingIntent.getActivity(c,0,new Intent(c,MainActivity.class),flags);
        long day = HabitStore.today();
        String[] parts = MainActivity.locked(c) ? new String[0] : HabitStore.summary(c,day).split("\\t",4);
        int key = parts.length==4 ? Integer.parseInt(parts[0]) : 0;
        view.setTextViewText(label,parts.length==4 ? parts[1]+"  "+parts[3] : "Improved");
        view.setOnClickPendingIntent(label,open);
        view.setTextViewText(button,key>0 ? ("true".equals(parts[2]) ? "+250 ml" : "Check in") : "Open");
        view.setOnClickPendingIntent(button,key==0 ? open : PendingIntent.getBroadcast(c,key,
                new Intent(c,HabitWidget.class).setAction(ACTION).putExtra("habit",key).putExtra("day",day),flags));
        manager.updateAppWidget(name,view);
    }
}

package io.github.aregar.reporoost;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;

import java.util.concurrent.atomic.AtomicBoolean;

/** Background update check (Settings > Check in the background), with a notification for new releases. */
public class CheckJob extends JobService {
    private static final int JOB_ID = 1;
    private static final int NOTIFICATION_ID = 1;
    static final String CHANNEL = "updates";

    private final AtomicBoolean cancel = new AtomicBoolean();

    /** Schedule (hours > 0) or cancel (0) the periodic check. */
    static void schedule(Context ctx, int hours) {
        JobScheduler js = ctx.getSystemService(JobScheduler.class);
        if (js == null) {
            return;
        }
        if (hours <= 0) {
            js.cancel(JOB_ID);
            return;
        }
        JobInfo job = new JobInfo.Builder(JOB_ID, new ComponentName(ctx, CheckJob.class))
                .setPeriodic(hours * 3600_000L)
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .setPersisted(true)
                .build();
        js.schedule(job);
    }

    @Override
    public boolean onStartJob(JobParameters params) {
        if (!Checker.running.compareAndSet(false, true)) {
            return false; // the window is checking right now
        }
        cancel.set(false);
        new Thread(() -> {
            try {
                Checker.Result r = Checker.run(this, null, null, null, cancel);
                if (!r.newReleases.isEmpty()) {
                    notify(this, r);
                }
            } finally {
                Checker.running.set(false);
                jobFinished(params, false);
            }
        }, "RepoRoost background check").start();
        return true;
    }

    @Override
    public boolean onStopJob(JobParameters params) {
        cancel.set(true);
        return true;
    }

    static void createChannel(Context ctx) {
        NotificationManager nm = ctx.getSystemService(NotificationManager.class);
        if (nm != null) {
            NotificationChannel ch = new NotificationChannel(CHANNEL, "New releases", NotificationManager.IMPORTANCE_DEFAULT);
            ch.setDescription("New releases found by the background check");
            nm.createNotificationChannel(ch);
        }
    }

    private static void notify(Context ctx, Checker.Result r) {
        NotificationManager nm = ctx.getSystemService(NotificationManager.class);
        if (nm == null) {
            return;
        }
        createChannel(ctx);
        int n = r.newReleases.size();
        String title = n == 1 ? "New release: " + r.newReleases.get(0) : n + " new releases";
        Notification.InboxStyle style = new Notification.InboxStyle();
        for (int i = 0; i < Math.min(n, 6); i++) {
            style.addLine(r.newReleases.get(i));
        }
        if (n > 6) {
            style.setSummaryText("and " + (n - 6) + " more");
        }
        Intent open = new Intent(ctx, MainActivity.class).putExtra(MainActivity.EXTRA_FILTER, "update")
                .setFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        PendingIntent pi = PendingIntent.getActivity(ctx, 0, open, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        Notification note = new Notification.Builder(ctx, CHANNEL)
                .setSmallIcon(R.drawable.ic_notify)
                .setContentTitle(title)
                .setContentText(String.join(", ", r.newReleases))
                .setStyle(style)
                .setNumber(n)
                .setContentIntent(pi)
                .setAutoCancel(true)
                .build();
        try {
            nm.notify(NOTIFICATION_ID, note);
        } catch (SecurityException ignored) {
            // notification permission not granted
        }
    }
}

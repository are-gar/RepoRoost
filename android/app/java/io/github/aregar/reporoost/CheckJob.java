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

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.atomic.AtomicBoolean;

/**
 * Background update check (Settings > Check in the background), with a notification for new
 * releases; and a one-off job that checks the projects a rate limit left out, once it has reset.
 * In server mode the server checks; the periodic job only asks it for new releases (and notifies).
 */
public class CheckJob extends JobService {
    private static final int JOB_ID = 1;
    private static final int RESUME_JOB_ID = 2;
    private static final int NOTIFICATION_ID = 1;
    static final String CHANNEL = "updates";
    /** Server mode: the updates already notified ("key<TAB>tag" lines). */
    static final String P_SERVER_SEEN = "serverSeen";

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

    /** Check the projects the rate limit left out at {@code atSeconds} (Unix time), or soon after. */
    static void scheduleResume(Context ctx, long atSeconds) {
        JobScheduler js = ctx.getSystemService(JobScheduler.class);
        if (js == null) {
            return;
        }
        long delay = Math.max(0, atSeconds * 1000 - System.currentTimeMillis());
        JobInfo job = new JobInfo.Builder(RESUME_JOB_ID, new ComponentName(ctx, CheckJob.class))
                .setMinimumLatency(delay)
                .setOverrideDeadline(delay + 15 * 60_000L)
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .setPersisted(true)
                .build();
        js.schedule(job);
    }

    @Override
    public boolean onStartJob(JobParameters params) {
        boolean resume = params.getJobId() == RESUME_JOB_ID;
        Remote.load(this);
        if (Remote.on()) {
            if (resume) {
                return false; // the server picks up after a rate limit itself
            }
            new Thread(() -> {
                try {
                    List<String> fresh = serverNews(this);
                    if (!fresh.isEmpty()) {
                        notify(this, fresh);
                    }
                } finally {
                    jobFinished(params, false);
                }
            }, "RepoRoost server news").start();
            return true;
        }
        if (!Checker.running.compareAndSet(false, true)) {
            if (resume) {
                scheduleResume(this, System.currentTimeMillis() / 1000 + 120); // after the running check
            }
            return false; // the window is checking right now
        }
        cancel.set(false);
        new Thread(() -> {
            try {
                List<String> keys = null;
                if (resume) {
                    Core.open(this);
                    JSONArray a = Core.run("takeResume", null).optJSONArray("keys");
                    if (a == null || a.length() == 0) {
                        return; // nothing waits any more (checked meanwhile)
                    }
                    keys = new ArrayList<>();
                    for (int i = 0; i < a.length(); i++) {
                        keys.add(a.optString(i));
                    }
                }
                Checker.Result r = Checker.run(this, keys, keys == null ? null : "", null, cancel);
                if (!r.newReleases.isEmpty()) {
                    notify(this, r.newReleases);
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

    /**
     * Server mode: the updates the server has now that were not notified before ("Name release").
     * The first time after connecting only remembers them, so connecting does not notify about
     * everything already waiting. Empty when the server cannot be reached.
     */
    static List<String> serverNews(Context ctx) {
        List<String> fresh = new ArrayList<>();
        JSONObject v = Core.run("view", Core.args("query", "", "filter", "all", "allNew", true));
        JSONArray rows = v.optJSONArray("rows");
        if (!v.optBoolean("ok") || rows == null) {
            return fresh;
        }
        String before = Core.prefs(ctx).getString(P_SERVER_SEEN, null);
        Set<String> seen = new HashSet<>();
        if (before != null) {
            for (String line : before.split("\n")) {
                seen.add(line);
            }
        }
        StringBuilder now = new StringBuilder();
        for (int i = 0; i < rows.length(); i++) {
            JSONObject r = rows.optJSONObject(i);
            String id = r.optString("key") + "\t" + r.optString("latestTag");
            now.append(id).append('\n');
            if (before != null && !seen.contains(id)) {
                fresh.add(r.optString("title") + " " + r.optString("release"));
            }
        }
        Core.prefs(ctx).edit().putString(P_SERVER_SEEN, now.toString()).apply();
        return fresh;
    }

    private static void notify(Context ctx, List<String> newReleases) {
        NotificationManager nm = ctx.getSystemService(NotificationManager.class);
        if (nm == null) {
            return;
        }
        createChannel(ctx);
        int n = newReleases.size();
        String title = n == 1 ? "New release: " + newReleases.get(0) : n + " new releases";
        Notification.InboxStyle style = new Notification.InboxStyle();
        for (int i = 0; i < Math.min(n, 6); i++) {
            style.addLine(newReleases.get(i));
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
                .setContentText(String.join(", ", newReleases))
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

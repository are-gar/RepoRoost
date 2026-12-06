package io.github.aregar.reporoost;

import android.content.Context;

import org.json.JSONArray;
import org.json.JSONObject;

import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Date;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * The update check, shared by the app window and the background jobs. Runs on the calling thread
 * (and a few helper threads).
 *
 * <p>With a token, GitHub projects are first asked for 50 at a time through GraphQL (op
 * checkBatch); whatever is left is checked one by one by {@link #WORKERS} threads at once (op
 * checkOne). Each request goes through the core's ETag cache. When the rate limit is reached the
 * check stops, and the projects it did not reach are remembered with the time the limit resets
 * (op finishCheck); {@link CheckJob#scheduleResume} checks them then.
 */
final class Checker {
    /** Only one check at a time in the whole app (window or background job). */
    static final AtomicBoolean running = new AtomicBoolean();

    /** Requests at the same time (the core's CHECK_WORKERS on Windows is 6; phones get a few less). */
    static final int WORKERS = 4;
    /** Projects per GraphQL request (the core's GRAPHQL_BATCH). */
    static final int BATCH = 50;

    interface Listener {
        void progress(int done, int total);
    }

    static final class Result {
        int total;
        int checked;
        int updates;
        int errors;
        /** Projects answered by GraphQL, in how many requests. */
        int batched;
        int batches;
        /** "Name release" of releases found for the first time by this check. */
        final List<String> newReleases = new ArrayList<>();
        /** The rate-limit message if the check stopped there. */
        String limit;
        /** When the projects the rate limit left out will be checked (Unix seconds), 0 = none. */
        long resumeAt;
        int waiting;
        boolean stopped;
        /** Set if saving failed. */
        String saveError;

        String summary() {
            StringBuilder s = new StringBuilder();
            s.append("Checked ").append(checked).append(checked == 1 ? " project" : " projects");
            s.append(": ").append(updates).append(updates == 1 ? " update" : " updates");
            if (errors > 0) {
                s.append(", ").append(errors).append(errors == 1 ? " error" : " errors");
            }
            if (batched > 0) {
                s.append(" (").append(batched).append(" via GraphQL in ").append(batches).append(batches == 1 ? " request)" : " requests)");
            }
            s.append('.');
            if (stopped) {
                s.append(" Stopped; ").append(total - checked).append(" not checked.");
            }
            if (limit != null) {
                s.append(' ').append(limit.endsWith(".") ? limit : limit + ".");
                if (waiting > 0 && resumeAt > 0) {
                    String when = new SimpleDateFormat("HH:mm", Locale.getDefault()).format(new Date(resumeAt * 1000));
                    s.append(' ').append(waiting).append(waiting == 1 ? " project" : " projects")
                            .append(" not checked yet; they will be checked automatically at ").append(when).append('.');
                }
            }
            if (saveError != null) {
                s.append(' ').append(saveError);
            }
            return s.toString();
        }

        /** Count one checkOne / checkBatch answer. */
        synchronized void add(JSONObject o) {
            checked++;
            if (o.optBoolean("update")) {
                updates++;
            }
            if (o.optBoolean("error")) {
                errors++;
            }
            if (o.optBoolean("newRelease")) {
                newReleases.add(o.optString("name") + " " + o.optString("release"));
            }
        }
    }

    private Checker() {}

    private static String lines(List<String> keys) {
        return String.join("\n", keys);
    }

    /**
     * Check {@code keys}, or when null every project of tab {@code tab} ("" = Main, null = every
     * project in every tab; only that counts as a full check). The caller must have set
     * {@link #running} (and clears it afterwards).
     */
    static Result run(Context ctx, List<String> keys, String tab, Listener listener, AtomicBoolean cancel) {
        Core.open(ctx);
        boolean all = keys == null && tab == null;
        if (keys == null) {
            keys = new ArrayList<>();
            JSONArray a = Core.run("checkKeys", tab == null ? Core.args("all", true) : Core.args("tab", tab)).optJSONArray("keys");
            for (int i = 0; a != null && i < a.length(); i++) {
                keys.add(a.optString(i));
            }
        }
        final List<String> todo = keys;
        Result r = new Result();
        r.total = todo.size();
        String now = Core.now();
        AtomicInteger done = new AtomicInteger();
        Set<String> finished = Collections.synchronizedSet(new HashSet<>());
        AtomicBoolean stop = cancel != null ? cancel : new AtomicBoolean();

        // 1. GraphQL batches (the bridge answers rest = everything when there is no token)
        List<String> rest = new ArrayList<>();
        for (int from = 0; from < todo.size(); from += BATCH) {
            List<String> chunk = todo.subList(from, Math.min(todo.size(), from + BATCH));
            if (stop.get()) {
                rest.addAll(chunk);
                continue;
            }
            JSONObject o = Core.run("checkBatch", Core.args("keys", lines(chunk), "now", now));
            JSONArray res = o.optJSONArray("results");
            if (res != null && res.length() > 0) {
                r.batches++;
            }
            for (int i = 0; res != null && i < res.length(); i++) {
                JSONObject x = res.optJSONObject(i);
                r.add(x);
                r.batched++;
                finished.add(x.optString("key"));
                done.incrementAndGet();
            }
            JSONArray left = o.optJSONArray("rest");
            if (left == null) {
                rest.addAll(chunk);
            } else {
                for (int i = 0; i < left.length(); i++) {
                    rest.add(left.optString(i));
                }
            }
            if (listener != null) {
                listener.progress(done.get(), r.total);
            }
            if (!o.optBoolean("graphql", true)) {
                // no token or GraphQL unavailable: the remaining chunks go the usual way at once
                for (int k = from + BATCH; k < todo.size(); k++) {
                    rest.add(todo.get(k));
                }
                break;
            }
        }

        // 2. the rest, a few at a time
        AtomicInteger next = new AtomicInteger();
        AtomicBoolean limited = new AtomicBoolean();
        final long[] resetAt = {0};
        ExecutorService pool = Executors.newFixedThreadPool(Math.max(1, Math.min(WORKERS, rest.size())));
        for (int w = 0; w < WORKERS; w++) {
            pool.execute(() -> {
                while (!stop.get() && !limited.get()) {
                    int i = next.getAndIncrement();
                    if (i >= rest.size()) {
                        return;
                    }
                    String key = rest.get(i);
                    JSONObject o = Core.run("checkOne", Core.args("key", key, "now", now));
                    if (o.has("rateLimit")) {
                        synchronized (r) {
                            if (r.limit == null) {
                                r.limit = o.optString("rateLimit");
                                resetAt[0] = o.optLong("resetAt");
                            }
                        }
                        limited.set(true);
                        return;
                    }
                    if (o.optBoolean("ok")) { // not ok = removed meanwhile
                        r.add(o);
                    }
                    finished.add(key);
                    int d = done.incrementAndGet();
                    if (listener != null) {
                        listener.progress(d, r.total);
                    }
                }
            });
        }
        pool.shutdown();
        try {
            while (!pool.awaitTermination(1, TimeUnit.SECONDS)) {
                // waiting for the workers (Stop is looked at between requests)
            }
        } catch (InterruptedException e) {
            stop.set(true);
            Thread.currentThread().interrupt();
        }
        r.stopped = r.limit == null && stop.get();

        // 3. save; a rate-limited check remembers what it did not reach
        List<String> unchecked = new ArrayList<>();
        if (r.limit != null) {
            for (String k : todo) {
                if (!finished.contains(k)) {
                    unchecked.add(k);
                }
            }
        }
        boolean full = all && r.limit == null && !r.stopped;
        JSONObject f = Core.run("finishCheck", Core.args("full", full, "now", now, "unchecked", lines(unchecked), "resetAt", resetAt[0]));
        if (!f.optBoolean("ok")) {
            r.saveError = f.optString("message");
        }
        r.waiting = f.optInt("waiting");
        r.resumeAt = r.waiting > 0 ? f.optLong("resumeAt") : 0;
        if (r.resumeAt > 0) {
            CheckJob.scheduleResume(ctx, r.resumeAt);
        }
        return r;
    }
}

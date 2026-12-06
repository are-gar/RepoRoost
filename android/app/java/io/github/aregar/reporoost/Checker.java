package io.github.aregar.reporoost;

import android.content.Context;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.atomic.AtomicBoolean;

/** The update check, shared by the app window and the background job. Runs on the calling thread. */
final class Checker {
    /** Only one check at a time in the whole app (window or background job). */
    static final AtomicBoolean running = new AtomicBoolean();

    interface Listener {
        void progress(int done, int total);
    }

    static final class Result {
        int total;
        int checked;
        int updates;
        int errors;
        /** "Name release" of releases found for the first time by this check. */
        final List<String> newReleases = new ArrayList<>();
        /** The rate-limit message if the check stopped there. */
        String limit;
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
            s.append('.');
            if (stopped) {
                s.append(" Stopped; ").append(total - checked).append(" not checked.");
            }
            if (limit != null) {
                s.append(' ').append(limit);
            }
            if (saveError != null) {
                s.append(' ').append(saveError);
            }
            return s.toString();
        }
    }

    private Checker() {}

    /**
     * Check {@code keys}, or when null every project of tab {@code tab} ("" = Main, null = every
     * project in every tab; only that counts as a full check). The
     * caller must have set {@link #running} (and clears it afterwards).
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
        Result r = new Result();
        r.total = keys.size();
        String now = Core.now();
        for (int i = 0; i < keys.size(); i++) {
            if (cancel != null && cancel.get()) {
                r.stopped = true;
                break;
            }
            if (listener != null) {
                listener.progress(i, r.total);
            }
            JSONObject o = Core.run("checkOne", Core.args("key", keys.get(i), "now", now));
            if (o.has("rateLimit")) {
                r.limit = o.optString("rateLimit");
                break; // no point continuing
            }
            if (!o.optBoolean("ok")) {
                continue; // removed meanwhile
            }
            r.checked++;
            if (o.optBoolean("update")) {
                r.updates++;
            }
            if (o.optBoolean("error")) {
                r.errors++;
            }
            if (o.optBoolean("newRelease")) {
                r.newReleases.add(o.optString("name") + " " + o.optString("release"));
            }
        }
        boolean full = all && r.limit == null && !r.stopped;
        JSONObject f = Core.run("finishCheck", Core.args("full", full, "now", now));
        if (!f.optBoolean("ok")) {
            r.saveError = f.optString("message");
        }
        return r;
    }
}

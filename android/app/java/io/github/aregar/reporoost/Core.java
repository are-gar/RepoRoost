package io.github.aregar.reporoost;

import android.content.Context;
import android.content.SharedPreferences;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.File;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

/**
 * The Rust core (android/rust, which wraps reporoost-core). Every operation is one call:
 * {@code call(op, argsJson)} returns a JSON object with at least "ok" and often "message". In server
 * mode the same operations go to the RepoRoost server instead ({@link Remote}).
 */
final class Core {
    static {
        System.loadLibrary("reporoost_android");
    }

    private Core() {}

    private static native String call(String op, String argsJson);

    /** Operations that always stay in the app, also in server mode. */
    private static boolean localOnly(String op) {
        return op.equals("open") || op.equals("setToken") || op.equals("about");
    }

    /**
     * Run an operation: on the local core, or in server mode on the RepoRoost server ({@link Remote};
     * then never from the UI thread, see {@link MainActivity#call}).
     */
    static JSONObject run(String op, JSONObject args) {
        if (Remote.on() && !localOnly(op)) {
            return Remote.call(op, args);
        }
        String out = call(op, args == null ? "{}" : args.toString());
        try {
            return new JSONObject(out == null ? "" : out);
        } catch (JSONException e) {
            return args("ok", false, "message", "Internal error: " + e.getMessage());
        }
    }

    /** args("key", value, "key2", value2, ...) */
    static JSONObject args(Object... kv) {
        JSONObject o = new JSONObject();
        try {
            for (int i = 0; i + 1 < kv.length; i += 2) {
                o.put((String) kv[i], kv[i + 1]);
            }
        } catch (JSONException ignored) {
            // keys are never null
        }
        return o;
    }

    /** Local time as "YYYY-MM-DDTHH:MM:SS", the format projects.json uses. */
    static String now() {
        return new SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss", Locale.US).format(new Date());
    }

    static SharedPreferences prefs(Context ctx) {
        return ctx.getApplicationContext().getSharedPreferences("reporoost", Context.MODE_PRIVATE);
    }

    /** Load projects.json from the app's private storage (once per process) and hand over the token. */
    static synchronized JSONObject open(Context ctx) {
        File file = new File(ctx.getApplicationContext().getFilesDir(), "projects.json");
        JSONObject r = run("open", args("path", file.getPath()));
        run("setToken", args("token", prefs(ctx).getString("token", "")));
        return r;
    }
}

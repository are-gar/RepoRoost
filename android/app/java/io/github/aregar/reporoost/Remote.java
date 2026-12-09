package io.github.aregar.reporoost;

import android.content.Context;
import android.content.SharedPreferences;
import android.os.Looper;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.SocketTimeoutException;
import java.net.URL;
import java.net.UnknownHostException;
import java.nio.charset.StandardCharsets;

/**
 * Server mode: the list lives on a RepoRoost server (the Docker web version, server/ in the
 * repository) and every operation is sent there as {@code POST /api/<op>} instead of to the local
 * core. The server checks for updates itself, on its own schedule; the app shows its list.
 *
 * <p>Signing in sends the password once; the server answers with a session id, which is kept in the
 * app's private preferences (never the password). Calls must not run on the UI thread.
 */
final class Remote {
    private static final String P_URL = "serverUrl";
    private static final String P_TOKEN = "serverToken";
    private static final int MAX_BODY = 12 * 1024 * 1024;

    /** Set at start and when connecting / disconnecting; read by {@link Core#run}. */
    static volatile String url = "";
    private static volatile String token = "";

    private Remote() {}

    static boolean on() {
        return !url.isEmpty() && !token.isEmpty();
    }

    /** Load the saved server (call once at start, before the first operation). */
    static void load(Context ctx) {
        SharedPreferences p = Core.prefs(ctx);
        url = p.getString(P_URL, "");
        token = p.getString(P_TOKEN, "");
    }

    static String savedUrl(Context ctx) {
        return Core.prefs(ctx).getString(P_URL, "");
    }

    /** "192.168.1.20:7878" or "http://host:7878/" -> "http://host:7878" (no trailing slash). */
    static String normalize(String typed) {
        String u = typed.trim();
        while (u.endsWith("/")) {
            u = u.substring(0, u.length() - 1);
        }
        if (!u.isEmpty() && !u.startsWith("http://") && !u.startsWith("https://")) {
            u = "http://" + u;
        }
        return u;
    }

    /** Sign in; on success the server is remembered and server mode is on. Not on the UI thread. */
    static JSONObject connect(Context ctx, String typedUrl, String password) {
        String u = normalize(typedUrl);
        if (u.isEmpty()) {
            return Core.args("ok", false, "message", "Enter the server's address, for example http://192.168.1.20:7878");
        }
        JSONObject r = post(u, "/api/login", Core.args("password", password), null);
        if (r.optBoolean("ok") && !r.optString("token").isEmpty()) {
            Core.prefs(ctx).edit().putString(P_URL, u).putString(P_TOKEN, r.optString("token")).apply();
            url = u;
            token = r.optString("token");
            return Core.args("ok", true, "message", "Connected to " + u + " (server " + r.optString("version") + ").");
        }
        if (r.optBoolean("ok")) {
            return Core.args("ok", false, "message", "That address answered, but it does not look like a RepoRoost server.");
        }
        return r;
    }

    /** Leave server mode (the session is ended on the server when it can be reached). */
    static void disconnect(Context ctx) {
        String u = url, t = token;
        Core.prefs(ctx).edit().remove(P_TOKEN).apply();
        token = "";
        if (!u.isEmpty() && !t.isEmpty()) {
            new Thread(() -> post(u, "/api/logout", new JSONObject(), t), "RepoRoost sign out").start();
        }
    }

    /** One operation on the server. */
    static JSONObject call(String op, JSONObject args) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            // a programming error: network on the UI thread would freeze the app
            return Core.args("ok", false, "message", "Internal error: " + op + " was called on the UI thread in server mode.");
        }
        return post(url, "/api/" + op, args == null ? new JSONObject() : args, token);
    }

    private static JSONObject post(String base, String path, JSONObject args, String session) {
        HttpURLConnection c = null;
        try {
            c = (HttpURLConnection) new URL(base + path).openConnection();
            c.setRequestMethod("POST");
            c.setConnectTimeout(8000);
            c.setReadTimeout(60000); // adding a project or reading release notes waits for GitHub
            c.setInstanceFollowRedirects(false);
            c.setUseCaches(false);
            c.setRequestProperty("User-Agent", "RepoRoost-Android");
            c.setRequestProperty("Content-Type", "application/json");
            c.setRequestProperty("X-RepoRoost", "1");
            if (session != null && !session.isEmpty()) {
                c.setRequestProperty("Authorization", "Bearer " + session);
            }
            byte[] bytes = args.toString().getBytes(StandardCharsets.UTF_8);
            c.setDoOutput(true);
            c.setFixedLengthStreamingMode(bytes.length);
            try (OutputStream out = c.getOutputStream()) {
                out.write(bytes);
            }
            int status = c.getResponseCode();
            InputStream in = status >= 400 ? c.getErrorStream() : c.getInputStream();
            String text = in == null ? "" : read(in);
            if (status == 401) {
                return Core.args("ok", false, "signedOut", true,
                        "message", "Signed out of the RepoRoost server. Connect again in Settings > Server.");
            }
            if (text == null) {
                return Core.args("ok", false, "message", "The server's answer was too large.");
            }
            try {
                return new JSONObject(text);
            } catch (JSONException e) {
                return Core.args("ok", false, "message", "Unexpected answer from " + base + " (HTTP " + status + "). Is this a RepoRoost server?");
            }
        } catch (SocketTimeoutException e) {
            return offline("the server did not answer in time");
        } catch (UnknownHostException e) {
            return offline("unknown server name");
        } catch (IOException | RuntimeException e) {
            return offline(e.getMessage() == null ? e.getClass().getSimpleName() : e.getMessage());
        } finally {
            if (c != null) {
                c.disconnect();
            }
        }
    }

    private static JSONObject offline(String why) {
        return Core.args("ok", false, "offline", true, "message",
                "Cannot reach the RepoRoost server (" + why + "). Away from home it is only reachable over the VPN.");
    }

    private static String read(InputStream in) throws IOException {
        try (InputStream s = in) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buf = new byte[32 * 1024];
            int n;
            while ((n = s.read(buf)) > 0) {
                out.write(buf, 0, n);
                if (out.size() > MAX_BODY) {
                    return null;
                }
            }
            return new String(out.toByteArray(), StandardCharsets.UTF_8);
        }
    }
}

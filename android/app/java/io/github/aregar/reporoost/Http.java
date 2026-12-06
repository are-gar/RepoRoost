package io.github.aregar.reporoost;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.SocketTimeoutException;
import java.net.URL;
import java.net.UnknownHostException;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

import javax.net.ssl.SSLException;

/**
 * HTTP for the Rust core (called from native code, see android/rust/src/lib.rs). Uses Android's
 * own HTTPS stack, so the phone's certificates (including user-installed ones for self-hosted
 * servers) and proxy settings apply.
 */
final class Http {
    private static final int MAX_BODY = 8 * 1024 * 1024;

    private Http() {}

    /**
     * @param headers "Name: value" lines separated by \n
     * @param body sent with the request when not empty (GraphQL POST), as UTF-8
     * @return {status, rateRemaining, rateReset (local HH:mm), body, etag, rateReset (Unix seconds)};
     *     status "-1" = the server could not be reached, body is then the reason. A 304 (Not
     *     Modified, the answer to If-None-Match) comes back as 304 with an empty body.
     */
    static String[] request(String method, String url, String headers, String body) {
        HttpURLConnection c = null;
        try {
            c = (HttpURLConnection) new URL(url).openConnection();
            c.setRequestMethod(method);
            c.setConnectTimeout(15000);
            c.setReadTimeout(15000);
            c.setInstanceFollowRedirects(true);
            c.setUseCaches(false); // conditional requests are handled by the core's own cache
            c.setRequestProperty("User-Agent", "RepoRoost");
            for (String line : headers.split("\n")) {
                int i = line.indexOf(':');
                if (i > 0) {
                    c.setRequestProperty(line.substring(0, i).trim(), line.substring(i + 1).trim());
                }
            }
            if (body != null && !body.isEmpty()) {
                byte[] bytes = body.getBytes(StandardCharsets.UTF_8);
                c.setDoOutput(true);
                c.setFixedLengthStreamingMode(bytes.length);
                try (java.io.OutputStream out = c.getOutputStream()) {
                    out.write(bytes);
                }
            }
            int status = c.getResponseCode();
            String remaining = c.getHeaderField("X-RateLimit-Remaining");
            String reset = c.getHeaderField("X-RateLimit-Reset");
            String resetText = "";
            if (reset != null) {
                try {
                    long t = Long.parseLong(reset.trim());
                    resetText = new SimpleDateFormat("HH:mm", Locale.getDefault()).format(new Date(t * 1000));
                } catch (NumberFormatException ignored) {
                    // no reset time then
                }
            }
            String etag = c.getHeaderField("ETag");
            InputStream in = status == 304 ? null : status >= 400 ? c.getErrorStream() : c.getInputStream();
            String text = in == null ? "" : read(in);
            if (text == null) {
                return fail("The server's answer was too large.");
            }
            return new String[] {String.valueOf(status), remaining == null ? "" : remaining, resetText, text,
                    etag == null ? "" : etag, reset == null ? "" : reset.trim()};
        } catch (SocketTimeoutException e) {
            return fail("Network error: the request timed out.");
        } catch (UnknownHostException e) {
            return fail("Network error: cannot reach the server (no internet connection, or unknown server name).");
        } catch (SSLException e) {
            return fail("Network error: secure connection failed (" + e.getMessage() + ").");
        } catch (IOException | RuntimeException e) {
            return fail("Network error: " + (e.getMessage() == null ? e.getClass().getSimpleName() : e.getMessage()) + ".");
        } finally {
            if (c != null) {
                c.disconnect();
            }
        }
    }

    private static String[] fail(String why) {
        return new String[] {"-1", "", "", why, "", ""};
    }

    /** The body as UTF-8 text, or null if it is larger than MAX_BODY. */
    private static String read(InputStream in) throws IOException {
        try (InputStream s = in) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buf = new byte[16 * 1024];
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

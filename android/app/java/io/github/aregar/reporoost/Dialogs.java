package io.github.aregar.reporoost;

import android.app.AlertDialog;
import android.content.pm.PackageManager;
import android.os.Build;
import android.text.InputType;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.Spinner;
import android.widget.TextView;

import org.json.JSONArray;
import org.json.JSONObject;

/** The app's larger dialogs (Settings, Sort, About, Release notes, Tab rule), kept out of MainActivity. */
final class Dialogs {
    static final String[] INTERVAL_TEXT = {"Off", "Every hour", "Every 3 hours", "Every 6 hours", "Every 12 hours", "Once a day"};
    static final int[] INTERVAL_HOURS = {0, 1, 3, 6, 12, 24};

    private Dialogs() {}

    static void showSort(MainActivity a) {
        a.call("getSettings", null, s -> sortDialog(a, s));
    }

    private static void sortDialog(MainActivity a, JSONObject s) {
        final String[] labels = {"Updates first, then A-Z", "Name A-Z", "Newest release first", "Status", "My order (tap and hold a project to drag it)"};
        final String[] cols = {"", "name", "published", "status", "manual"};
        final boolean[] asc = {true, true, false, true, true};
        int sel = 0;
        for (int i = 0; i < cols.length; i++) {
            if (cols[i].equals(s.optString("sortCol")) && (i == 0 || asc[i] == s.optBoolean("sortAsc", true))) {
                sel = i;
            }
        }
        new AlertDialog.Builder(a)
                .setTitle("Sort by")
                .setSingleChoiceItems(labels, sel, (dlg, which) -> {
                    dlg.dismiss();
                    a.call("setSettings", Core.args("sortCol", cols[which], "sortAsc", asc[which]), null);
                    a.refresh();
                })
                .show();
    }

    static void showSettings(MainActivity a) {
        a.call("getSettings", null, s -> {
            if (!s.optBoolean("ok") && Remote.on()) {
                // the server cannot be reached: still offer to change the server
                new AlertDialog.Builder(a).setTitle("Settings").setMessage(s.optString("message"))
                        .setPositiveButton("Server\u2026", (d, w) -> showServer(a)).setNegativeButton("Close", null).show();
                return;
            }
            settingsDialog(a, s);
        });
    }

    private static void settingsDialog(MainActivity a, JSONObject s) {
        final boolean server = Remote.on();
        LinearLayout box = new LinearLayout(a);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(a.dp(24), a.dp(8), a.dp(24), 0);

        if (server) {
            box.addView(a.label("RepoRoost server"));
            box.addView(a.note("Connected to " + Remote.url + ". The list, the checks and these settings are on the server; "
                    + "it checks on its own schedule with its own token. Theme and notifications are this phone's."));
        }
        box.addView(a.label("GitHub token (optional)"));
        EditText token = new EditText(a);
        token.setSingleLine(true);
        token.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        token.setHint("ghp_… or github_pat_…");
        token.setText(Core.prefs(a).getString("token", ""));
        box.addView(token);
        TextView tokenNote = a.note("With a token, GitHub projects are checked 50 at a time (GraphQL) and the limit is 5,000 checks an hour "
                + "instead of 60. A token without any scopes is enough. It is kept in this app's private storage and never exported.");
        box.addView(tokenNote);
        if (server) { // the server uses its own token
            box.getChildAt(box.getChildCount() - 3).setVisibility(android.view.View.GONE);
            token.setVisibility(android.view.View.GONE);
            tokenNote.setVisibility(android.view.View.GONE);
        }

        CheckBox onLaunch = new CheckBox(a);
        onLaunch.setText(server ? "Check for updates when the server starts" : "Check for updates when the app opens");
        onLaunch.setChecked(s.optBoolean("checkOnLaunch", true));
        box.addView(onLaunch);
        CheckBox topics = new CheckBox(a);
        topics.setText("Give new projects their topics as tags");
        topics.setChecked(s.optBoolean("topicsAsTags"));
        box.addView(topics);

        box.addView(a.label(server ? "Notify about new releases" : "Check in the background"));
        Spinner interval = a.spinner(INTERVAL_TEXT);
        int hours = Core.prefs(a).getInt("interval", 0);
        for (int i = 0; i < INTERVAL_HOURS.length; i++) {
            if (INTERVAL_HOURS[i] == hours) {
                interval.setSelection(i);
            }
        }
        box.addView(interval);
        box.addView(a.note(server
                ? "Asks the server this often for new releases and sends a notification. It works when the phone can reach the server "
                        + "(at home, or over the VPN). Android decides the exact time, to save battery."
                : "Sends a notification when new releases are found. Android decides the exact time, to save battery."));

        box.addView(a.label("Theme"));
        Spinner theme = a.spinner(MainActivity.THEME_TEXT);
        String themeNow = Core.prefs(a).getString("theme", "system");
        for (int i = 0; i < MainActivity.THEME_VALUES.length; i++) {
            if (MainActivity.THEME_VALUES[i].equals(themeNow)) {
                theme.setSelection(i);
            }
        }
        box.addView(theme);

        box.addView(a.label("Highlight colour for updates"));
        JSONArray names = s.optJSONArray("updateColorNames");
        String[] colorNames = new String[names == null ? 0 : names.length()];
        for (int i = 0; i < colorNames.length; i++) {
            colorNames[i] = names.optString(i);
        }
        Spinner color = a.spinner(colorNames);
        color.setSelection(Math.min(s.optInt("updateColor"), Math.max(colorNames.length - 1, 0)));
        box.addView(color);

        new AlertDialog.Builder(a)
                .setTitle("Settings")
                .setView(a.scroll(box))
                .setPositiveButton("Save", (dlg, w) -> {
                    int h = INTERVAL_HOURS[interval.getSelectedItemPosition()];
                    Core.prefs(a).edit().putString("token", token.getText().toString().trim()).putInt("interval", h).apply();
                    Core.run("setToken", Core.args("token", token.getText().toString().trim()));
                    a.act("setSettings", Core.args("checkOnLaunch", onLaunch.isChecked(), "topicsAsTags", topics.isChecked(),
                            "updateColor", color.getSelectedItemPosition()));
                    CheckJob.schedule(a, h);
                    if (h > 0 && Build.VERSION.SDK_INT >= 33
                            && a.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                        a.requestPermissions(new String[] {android.Manifest.permission.POST_NOTIFICATIONS}, MainActivity.REQ_NOTIFY);
                    }
                    a.loadSettings();
                    String newTheme = MainActivity.THEME_VALUES[theme.getSelectedItemPosition()];
                    if (!newTheme.equals(themeNow)) {
                        Core.prefs(a).edit().putString("theme", newTheme).apply();
                        a.recreate(); // the new theme applies when the screen is rebuilt
                        return;
                    }
                    a.refresh();
                })
                .setNegativeButton("Cancel", null)
                .setNeutralButton("Server\u2026", (dlg, w) -> showServer(a))
                .show();
    }

    /**
     * Settings > Server: connect to a RepoRoost server (the Docker web version) so the list comes
     * from there, or disconnect and use the list on this phone again (it is kept while connected).
     */
    static void showServer(MainActivity a) {
        showServer(a, null);
    }

    /** The server dialog; {@code onCancel} (if set) runs when it is closed without connecting
     *  (the Welcome page uses it to come back). */
    static void showServer(MainActivity a, Runnable onCancel) {
        if (Remote.on()) {
            new AlertDialog.Builder(a)
                    .setTitle("RepoRoost server")
                    .setMessage("Connected to " + Remote.url + ".\n\nThe list, the checks and the list settings are on the server; "
                            + "changes you make here are made there. Away from home the server is reachable over the VPN only.\n\n"
                            + "Disconnect to use the list on this phone again (it was kept as it was).")
                    .setPositiveButton("Close", null)
                    .setNegativeButton("Disconnect", (d, w) -> {
                        Remote.disconnect(a);
                        a.serverChanged("Disconnected from the server. This is the list on this phone.");
                    })
                    .show();
            return;
        }
        LinearLayout box = new LinearLayout(a);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(a.dp(24), a.dp(8), a.dp(24), 0);
        box.addView(a.note("Use the list of a RepoRoost server (the Docker web version) instead of the list on this phone. "
                + "The server checks for updates itself. The list on this phone is kept and comes back when you disconnect."));
        box.addView(a.label("Server address"));
        EditText url = new EditText(a);
        url.setSingleLine(true);
        url.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        url.setHint("http://192.168.1.20:7878");
        url.setText(Remote.savedUrl(a));
        box.addView(url);
        box.addView(a.label("Password"));
        EditText pw = new EditText(a);
        pw.setSingleLine(true);
        pw.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        box.addView(pw);
        box.addView(a.note("The password is sent once to sign in and is not stored; the app keeps the server's session instead."));
        TextView status = a.note("");
        box.addView(status);
        AlertDialog d = new AlertDialog.Builder(a)
                .setTitle("Connect to a server")
                .setView(a.scroll(box))
                .setPositiveButton("Connect", null) // set below, so a failed attempt keeps the dialog open
                .setNegativeButton(onCancel == null ? "Cancel" : "Back", null)
                .create();
        boolean[] connected = {false};
        if (onCancel != null) {
            d.setOnDismissListener(x -> {
                if (!connected[0] && !a.isDestroyed()) {
                    onCancel.run();
                }
            });
        }
        d.setOnShowListener(x -> d.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v -> {
            v.setEnabled(false);
            status.setText("Connecting\u2026");
            String u = url.getText().toString(), p = pw.getText().toString();
            new Thread(() -> {
                JSONObject r = Remote.connect(a, u, p);
                a.runOnUiThread(() -> {
                    if (a.isDestroyed()) {
                        return;
                    }
                    if (r.optBoolean("ok")) {
                        connected[0] = true;
                        d.dismiss();
                        a.serverChanged(r.optString("message"));
                    } else {
                        v.setEnabled(true);
                        status.setText(r.optString("message"));
                    }
                });
            }, "RepoRoost connect").start();
        }));
        d.show();
        url.requestFocus();
    }

    static void showAbout(MainActivity a) {
        JSONObject about = Core.run("about", null);
        TextView t = new TextView(a);
        t.setText(about.optString("name") + " " + about.optString("version") + " for Android\n\n"
                + "New releases from the projects you follow: GitHub, GitLab, Codeberg, Gitea, Forgejo and self-hosted servers.\n\n"
                + "A fork of GitHub Release Tracker by santosasarno-code.\n\n" + about.optString("url")
                + (Remote.on() ? "\n\nServer mode: the list comes from " + Remote.url + "." : ""));
        t.setPadding(a.dp(24), a.dp(16), a.dp(24), 0);
        t.setTextIsSelectable(true);
        new AlertDialog.Builder(a)
                .setTitle("About")
                .setView(t)
                .setPositiveButton("OK", null)
                .setNeutralButton("Website", (dlg, w) -> a.openUrl(about.optString("url")))
                .show();
    }

    /** The release notes of a project's current release (read in the background by op "notes"). */
    static void showNotes(MainActivity a, JSONObject n) {
        TextView t = new TextView(a);
        t.setText(n.optString("text"));
        t.setTextSize(14);
        t.setTextIsSelectable(true);
        t.setPadding(a.dp(24), a.dp(8), a.dp(24), a.dp(8));
        String tag = n.optString("tag");
        String title = n.optString("title");
        new AlertDialog.Builder(a)
                .setTitle(n.optString("name") + " " + (tag.isEmpty() ? title : tag))
                .setMessage(title.equals(tag) || title.isEmpty() ? null : title)
                .setView(a.scroll(t))
                .setPositiveButton("Close", null)
                .setNeutralButton("Open release page", (d, w) -> a.openUrl(n.optString("url")))
                .show();
    }

    /** Tab menu > Tab rule: the tags that move projects from Main into tab {@code name}. */
    static void showTabRule(MainActivity a, String name, String rule) {
        EditText input = new EditText(a);
        input.setSingleLine(true);
        input.setHint("emulator, games");
        input.setText(rule);
        input.setSelection(input.getText().length());
        new AlertDialog.Builder(a)
                .setTitle("Tab rule for " + name)
                .setMessage("Projects in Main that get one of these tags move into this tab (separate tags with commas; empty = no rule). "
                        + "It also applies to the projects in Main now. Projects you put in another tab yourself stay there.")
                .setView(a.padded(input))
                .setPositiveButton("Save", (d, w) -> a.act("setTabTags", Core.args("name", name, "text", input.getText().toString())))
                .setNegativeButton("Cancel", null)
                .show();
        input.requestFocus();
    }
}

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
        final String[] labels = {"Updates first, then A-Z", "Name A-Z", "Newest release first", "Status", "My order (tap and hold a project to drag it)"};
        final String[] cols = {"", "name", "published", "status", "manual"};
        final boolean[] asc = {true, true, false, true, true};
        JSONObject s = Core.run("getSettings", null);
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
                    Core.run("setSettings", Core.args("sortCol", cols[which], "sortAsc", asc[which]));
                    a.refresh();
                })
                .show();
    }

    static void showSettings(MainActivity a) {
        JSONObject s = Core.run("getSettings", null);
        LinearLayout box = new LinearLayout(a);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(a.dp(24), a.dp(8), a.dp(24), 0);

        box.addView(a.label("GitHub token (optional)"));
        EditText token = new EditText(a);
        token.setSingleLine(true);
        token.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        token.setHint("ghp_… or github_pat_…");
        token.setText(Core.prefs(a).getString("token", ""));
        box.addView(token);
        box.addView(a.note("With a token, GitHub projects are checked 50 at a time (GraphQL) and the limit is 5,000 checks an hour "
                + "instead of 60. A token without any scopes is enough. It is kept in this app's private storage and never exported."));

        CheckBox onLaunch = new CheckBox(a);
        onLaunch.setText("Check for updates when the app opens");
        onLaunch.setChecked(s.optBoolean("checkOnLaunch", true));
        box.addView(onLaunch);
        CheckBox topics = new CheckBox(a);
        topics.setText("Give new projects their topics as tags");
        topics.setChecked(s.optBoolean("topicsAsTags"));
        box.addView(topics);

        box.addView(a.label("Check in the background"));
        Spinner interval = a.spinner(INTERVAL_TEXT);
        int hours = Core.prefs(a).getInt("interval", 0);
        for (int i = 0; i < INTERVAL_HOURS.length; i++) {
            if (INTERVAL_HOURS[i] == hours) {
                interval.setSelection(i);
            }
        }
        box.addView(interval);
        box.addView(a.note("Sends a notification when new releases are found. Android decides the exact time, to save battery."));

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
                    a.show(Core.run("setSettings", Core.args("checkOnLaunch", onLaunch.isChecked(), "topicsAsTags", topics.isChecked(),
                            "updateColor", color.getSelectedItemPosition())));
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
                .show();
    }

    static void showAbout(MainActivity a) {
        JSONObject about = Core.run("about", null);
        TextView t = new TextView(a);
        t.setText(about.optString("name") + " " + about.optString("version") + " for Android\n\n"
                + "New releases from the projects you follow: GitHub, GitLab, Codeberg, Gitea, Forgejo and self-hosted servers.\n\n"
                + "A fork of GitHub Release Tracker by santosasarno-code.\n\n" + about.optString("url"));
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
                .setPositiveButton("Save", (d, w) -> a.show(Core.run("setTabTags", Core.args("name", name, "text", input.getText().toString()))))
                .setNegativeButton("Cancel", null)
                .show();
        input.requestFocus();
    }
}

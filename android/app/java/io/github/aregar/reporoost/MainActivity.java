package io.github.aregar.reporoost;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.Point;
import android.graphics.RectF;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Typeface;
import android.graphics.drawable.BitmapDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.InsetDrawable;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.Editable;
import android.text.InputType;
import android.text.TextUtils;
import android.text.TextWatcher;
import android.util.TypedValue;
import android.view.DragEvent;
import android.view.GestureDetector;
import android.view.HapticFeedbackConstants;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.Menu;
import android.view.MenuItem;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.EditorInfo;
import android.widget.AdapterView;
import android.widget.ArrayAdapter;
import android.widget.BaseAdapter;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.Spinner;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

public class MainActivity extends Activity {
    static final String EXTRA_FILTER = "filter";

    private static final int REQ_IMPORT = 1;
    private static final int REQ_EXPORT = 2;
    private static final int REQ_NOTIFY = 3;
    private static final int MAX_IMPORT_BYTES = 5 * 1024 * 1024;

    private static final int M_ADD = 1, M_CHECK = 2, M_SEEN_ALL = 3, M_SORT = 4, M_IMPORT = 5, M_EXPORT = 6, M_SETTINGS = 7, M_ABOUT = 8;

    /** The status filters of reporoost-core (STATUS_FILTERS), plus "No tags". Tags are added after them. */
    private static final String[][] FILTERS = {
        {"all", "All projects"}, {"favorite", "★ Favorites"}, {"update", "Updates available"}, {"error", "Errors"},
        {"ok", "Up to date"}, {"none", "No releases"}, {"duplicate", "Possible duplicates"}, {"untagged", "No tags"},
    };

    /** Tag pill colours (background, text) by palette slot: the Windows app's palette. */
    private static final int[][] TAG_COLORS = {
        {0xa7e3b0, 0x14532d}, {0xfbd38d, 0x6b4000}, {0xa9cdf7, 0x123f7a}, {0xcdb9f5, 0x45247f},
        {0xf6a8b4, 0x7f1d2d}, {0x9ee0d6, 0x0b4f48}, {0xfbbf94, 0x7c3410}, {0xd1d5db, 0x374151},
        {0xf7e48a, 0x5c4a00}, {0xf5b2dc, 0x7a1650}, {0xb9bff5, 0x2a2f80}, {0xdcc3a8, 0x5a3818},
    };
    /** Row highlight for updates (background, text) by UPDATE_COLOR_NAMES index, dark and light. */
    private static final int[][] UPDATE_DARK = {
        {0x1e4a2c, 0xc8f5d2}, {0x4d4210, 0xffe9a6}, {0x1d3b5e, 0xcfe3ff}, {0x16484a, 0xc4f1ec}, {0x3a2c5c, 0xe2d6ff},
        {0x57203f, 0xffd3ec}, {0x5a3214, 0xffd9bd}, {0x5a1f26, 0xffd0d6}, {0x3f4248, 0xf0f1f3},
    };
    private static final int[][] UPDATE_LIGHT = {
        {0xd8f5dd, 0x1b1b1b}, {0xfff3cd, 0x1b1b1b}, {0xdbeafe, 0x1b1b1b}, {0xd3f3ef, 0x1b1b1b}, {0xebe3fb, 0x1b1b1b},
        {0xfbe0ef, 0x1b1b1b}, {0xfde4d0, 0x1b1b1b}, {0xfbdcdf, 0x1b1b1b}, {0xe6e8eb, 0x1b1b1b},
    };
    private static final String[] INTERVAL_TEXT = {"Off", "Every hour", "Every 3 hours", "Every 6 hours", "Every 12 hours", "Once a day"};
    private static final int[] INTERVAL_HOURS = {0, 1, 3, 6, 12, 24};

    private final ExecutorService bg = Executors.newSingleThreadExecutor();
    private final Handler ui = new Handler(Looper.getMainLooper());

    private EditText search;
    private Spinner filterSpin;
    private TextView status;
    private ProgressBar progress;
    private TextView empty;
    private final RowAdapter adapter = new RowAdapter();

    private final List<String> filterValues = new ArrayList<>();
    private String filter = "all";
    private boolean fillingFilter;
    private boolean busy;
    private AtomicBoolean cancel;
    private Menu menu;
    private String message = "";
    private boolean dark;
    private int updateColor;
    /** The tab strip under the search bar, and the tabs it shows (from the last refresh; Main first). */
    private LinearLayout tabBox;
    private HorizontalScrollView tabScroll;
    private JSONArray tabs = new JSONArray();
    private String currentTab = "";

    /** Drag and drop (tap and hold a project): the list, the project being dragged and its tab, where
     *  it would land (an index into the rows, 0..count; -1 = nowhere), and the edge auto-scroll. */
    private ListView listView;
    /** Pull the list down (at its top) to check the tab shown. */
    private PullToRefresh pull;
    private String dragKey;
    private String dragTab = "";
    private int dropIndex = -1;
    private float lastDragY;
    private int autoScroll;
    private final Runnable scroller = new Runnable() {
        @Override
        public void run() {
            if (autoScroll == 0 || dragKey == null) {
                return;
            }
            listView.scrollListBy(autoScroll);
            setDropIndex(dropIndexAt(lastDragY));
            ui.postDelayed(this, 16);
        }
    };
    private final Runnable refreshSoon = this::refresh;

    // -------------------------------------------------------------------------
    // Setup
    // -------------------------------------------------------------------------
    @Override
    protected void onCreate(Bundle state) {
        applyTheme();
        super.onCreate(state);
        CheckJob.createChannel(this);
        showLogo();
        buildLayout();
        JSONObject r = Core.open(this);
        String msg = r.optString("message");
        if (!msg.isEmpty()) {
            alert("Project list", msg);
        }
        loadSettings();
        handleIntent(getIntent());
        refresh();
        if (state == null && Core.run("getSettings", null).optBoolean("checkOnLaunch", true) && Core.run("view", Core.args("query", "", "filter", "all")).optInt("allTotal") > 0) {
            startCheck(null, true);
        }
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        handleIntent(intent);
        refresh();
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (!busy) {
            refresh(); // a background check may have changed the list
        }
    }

    @Override
    protected void onDestroy() {
        if (cancel != null) {
            cancel.set(true);
        }
        bg.shutdown();
        super.onDestroy();
    }

    private void handleIntent(Intent intent) {
        if (intent == null) {
            return;
        }
        String f = intent.getStringExtra(EXTRA_FILTER);
        if (f != null) {
            filter = f;
            intent.removeExtra(EXTRA_FILTER);
        }
        if (Intent.ACTION_SEND.equals(intent.getAction())) {
            String text = intent.getStringExtra(Intent.EXTRA_TEXT);
            intent.setAction(null);
            if (text != null) {
                Matcher m = Pattern.compile("https?://\\S+").matcher(text);
                showAddDialog(m.find() ? m.group() : text.trim());
            }
        }
    }

    /** Theme from Settings: "system" (follow the phone), "light", "dark" or "black" (OLED). */
    static final String[] THEME_VALUES = {"system", "light", "dark", "black"};
    static final String[] THEME_TEXT = {"Follow the system", "Light", "Dark", "Black (OLED)"};

    private void applyTheme() {
        String theme = Core.prefs(this).getString("theme", "system");
        boolean systemDark = (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        switch (theme) {
            case "light":
                setTheme(R.style.AppTheme_Light);
                dark = false;
                break;
            case "dark":
                setTheme(R.style.AppTheme_Dark);
                dark = true;
                break;
            case "black":
                setTheme(R.style.AppTheme_Black);
                dark = true;
                break;
            default:
                dark = systemDark; // AppTheme follows the system (values / values-night)
        }
    }

    /** The chicken before the title in the top bar. */
    private void showLogo() {
        if (getActionBar() == null) {
            return;
        }
        int size = dp(30);
        Bitmap src = BitmapFactory.decodeResource(getResources(), R.mipmap.ic_launcher);
        if (src == null) {
            return;
        }
        BitmapDrawable icon = new BitmapDrawable(getResources(), Bitmap.createScaledBitmap(src, size, size, true));
        getActionBar().setLogo(new InsetDrawable(icon, 0, 0, dp(12), 0));
        getActionBar().setDisplayUseLogoEnabled(true);
        getActionBar().setDisplayShowHomeEnabled(true);
    }

    private void loadSettings() {
        updateColor = Core.run("getSettings", null).optInt("updateColor", 0);
    }

    private int dp(float v) {
        return Math.round(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v, getResources().getDisplayMetrics()));
    }

    private int subColor() {
        return dark ? 0xff9aa0a6 : 0xff666666;
    }

    private void buildLayout() {
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);

        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(dp(12), dp(6), dp(8), 0);
        search = new EditText(this);
        search.setHint("Search (tag:name for a tag)");
        search.setSingleLine(true);
        search.setImeOptions(EditorInfo.IME_ACTION_SEARCH);
        search.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        search.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int a, int b, int c) {}
            @Override public void onTextChanged(CharSequence s, int a, int b, int c) {}
            @Override public void afterTextChanged(Editable s) {
                ui.removeCallbacks(refreshSoon);
                ui.postDelayed(refreshSoon, 200);
            }
        });
        bar.addView(search, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        filterSpin = new Spinner(this);
        filterSpin.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener() {
            @Override public void onItemSelected(AdapterView<?> parent, View view, int pos, long id) {
                if (!fillingFilter && pos < filterValues.size() && !filterValues.get(pos).equals(filter)) {
                    filter = filterValues.get(pos);
                    refresh();
                }
            }
            @Override public void onNothingSelected(AdapterView<?> parent) {}
        });
        bar.addView(filterSpin, new LinearLayout.LayoutParams(dp(150), ViewGroup.LayoutParams.WRAP_CONTENT));
        root.addView(bar);

        // tabs: one scrollable row of coloured pills (tap = show, long-press = menu, swipe the list = next/previous)
        tabScroll = new HorizontalScrollView(this);
        tabScroll.setHorizontalScrollBarEnabled(false);
        tabBox = new LinearLayout(this);
        tabBox.setOrientation(LinearLayout.HORIZONTAL);
        tabBox.setPadding(dp(12), dp(6), dp(12), dp(2));
        tabScroll.addView(tabBox);
        root.addView(tabScroll);

        status = new TextView(this);
        status.setPadding(dp(16), dp(2), dp(16), dp(4));
        status.setTextSize(13);
        status.setTextColor(subColor());
        root.addView(status);

        progress = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        progress.setVisibility(View.GONE);
        root.addView(progress, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(6)));

        ListView list = new ListView(this);
        listView = list;
        list.setAdapter(adapter);
        list.setDrawSelectorOnTop(true);
        list.setOnItemClickListener((parent, view, pos, id) -> showProjectDialog(adapter.rows.get(pos)));
        // tap and hold: drag the project to a new place in the list, or onto a tab
        list.setOnItemLongClickListener((parent, view, pos, id) -> {
            startRowDrag(view, adapter.rows.get(pos));
            return true;
        });
        list.setOnDragListener((v, e) -> {
            if (!(e.getLocalState() instanceof String)) {
                return false;
            }
            switch (e.getAction()) {
                case DragEvent.ACTION_DRAG_LOCATION: {
                    lastDragY = e.getY();
                    setDropIndex(dropIndexAt(lastDragY));
                    int edge = dp(64);
                    int speed = lastDragY < edge ? -dp(12) : (lastDragY > list.getHeight() - edge ? dp(12) : 0);
                    if (speed != autoScroll) {
                        autoScroll = speed;
                        ui.removeCallbacks(scroller);
                        if (speed != 0) {
                            ui.post(scroller);
                        }
                    }
                    return true;
                }
                case DragEvent.ACTION_DRAG_EXITED:
                    stopAutoScroll();
                    setDropIndex(-1);
                    return true;
                case DragEvent.ACTION_DROP:
                    stopAutoScroll();
                    dropOnList();
                    return true;
                case DragEvent.ACTION_DRAG_ENDED:
                    endDrag();
                    return true;
                default:
                    return true; // ACTION_DRAG_STARTED, ACTION_DRAG_ENTERED
            }
        });
        GestureDetector swipe = new GestureDetector(this, new GestureDetector.SimpleOnGestureListener() {
            @Override
            public boolean onFling(MotionEvent a, MotionEvent b, float vx, float vy) {
                if (a == null || b == null) {
                    return false;
                }
                float dx = b.getX() - a.getX(), dy = b.getY() - a.getY();
                if (Math.abs(dx) > dp(90) && Math.abs(dx) > 2 * Math.abs(dy) && Math.abs(vx) > 600) {
                    cycleTab(dx < 0 ? 1 : -1);
                    return true;
                }
                return false;
            }
        });
        list.setOnTouchListener((v, e) -> {
            swipe.onTouchEvent(e);
            return false;
        });
        empty = new TextView(this);
        empty.setPadding(dp(32), dp(48), dp(32), dp(32));
        empty.setGravity(Gravity.CENTER_HORIZONTAL);
        empty.setTextSize(15);
        empty.setTextColor(subColor());
        LinearLayout listBox = new LinearLayout(this);
        listBox.setOrientation(LinearLayout.VERTICAL);
        listBox.addView(empty, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        listBox.addView(list, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        pull = new PullToRefresh(this, list, dark);
        pull.addView(listBox, new ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        pull.setOnRefresh(() -> {
            if (busy) {
                pull.setRefreshing(false);
                toast("A check is already running.");
            } else if (dragKey != null) {
                pull.setRefreshing(false);
            } else {
                startCheck(null, false);
            }
        });
        root.addView(pull, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        setContentView(root);
    }

    // -------------------------------------------------------------------------
    // The list
    // -------------------------------------------------------------------------
    private void refresh() {
        JSONObject v = Core.run("view", Core.args("query", search.getText().toString(), "filter", filter));
        JSONArray rows = v.optJSONArray("rows");
        List<JSONObject> list = new ArrayList<>();
        for (int i = 0; rows != null && i < rows.length(); i++) {
            list.add(rows.optJSONObject(i));
        }
        adapter.rows = list;
        adapter.notifyDataSetChanged();
        fillFilter(v.optJSONArray("tags"));
        currentTab = v.optString("tab");
        JSONArray t = v.optJSONArray("tabs");
        fillTabs(t == null ? new JSONArray() : t);
        int total = v.optInt("total");
        if (total == 0 && v.optInt("allTotal") > 0) {
            empty.setText(currentTab.isEmpty()
                    ? "Nothing left in Main: every project is in one of your tabs.\n\nTap + to add one, or open a project and choose Move to tab \u2192 Main."
                    : "No projects in " + currentTab + " yet.\n\nOpen a project and choose Move to tab, or add one while this tab is shown.");
            empty.setVisibility(View.VISIBLE);
        } else if (total == 0) {
            empty.setText("No projects yet.\n\nTap + to add one: paste a GitHub, GitLab, Codeberg, Gitea or Forgejo link "
                    + "(or share a link to RepoRoost from your browser).\n\nAlready using RepoRoost on Windows? Use Export there, "
                    + "then menu → Import here.");
            empty.setVisibility(View.VISIBLE);
        } else if (list.isEmpty()) {
            empty.setText("Nothing matches the search or filter.");
            empty.setVisibility(View.VISIBLE);
        } else {
            empty.setVisibility(View.GONE);
        }
        if (!busy) {
            String summary = (tabs.length() <= 1 ? "" : (currentTab.isEmpty() ? "Main" : currentTab) + ": ") + total + (total == 1 ? " project" : " projects");
            if (list.size() != total) {
                summary = list.size() + " of " + summary;
            }
            int updates = v.optInt("updates");
            summary += " · " + updates + (updates == 1 ? " update" : " updates") + " · " + v.optString("lastSync");
            if (v.optBoolean("readOnly")) {
                summary += " · read-only";
            }
            status.setText(message.isEmpty() ? summary : message + "\n" + summary);
        }
    }

    // -------------------------------------------------------------------------
    // Tabs
    // -------------------------------------------------------------------------
    private void fillTabs(JSONArray list) {
        tabs = list;
        tabBox.removeAllViews();
        View selected = null;
        for (int i = 0; i < list.length(); i++) {
            JSONObject t = list.optJSONObject(i);
            String name = t.optString("name");
            boolean on = name.equalsIgnoreCase(currentTab);
            int updates = t.optInt("updates");
            String label = t.optString("label") + (updates > 0 ? " \u00b7 " + updates : "");
            // Every tab is filled with its colour, with white text (the palette is deep enough for
            // that, see TAB_COLORS in core); the one shown gets a ring in the text colour and bold text.
            int fill = 0xff000000 | t.optInt("rgb", 0x4A5568);
            int line = on ? (dark ? 0xffe8eaed : 0xff1b1b1b) : fill;
            TextView pill = tabPill(label, fill, line, 0xffffffff, on);
            pill.setOnClickListener(v -> selectTab(name));
            pill.setOnLongClickListener(v -> {
                showTabMenu(name);
                return true;
            });
            acceptDrops(pill, name);
            tabBox.addView(pill);
            if (on) {
                selected = pill;
            }
        }
        TextView plus = tabPill(list.length() <= 1 ? "+  New tab" : "+", Color.TRANSPARENT, subColor(), subColor(), false);
        plus.setOnClickListener(v -> newTab(null));
        acceptDrops(plus, null);
        tabBox.addView(plus);
        if (selected != null) {
            View sel = selected;
            tabScroll.post(() -> tabScroll.requestChildRectangleOnScreen(tabBox, new android.graphics.Rect(sel.getLeft(), 0, sel.getRight(), sel.getHeight()), false));
        }
    }

    private TextView tabPill(String text, int fill, int line, int fg, boolean bold) {
        TextView v = new TextView(this);
        v.setText(text);
        v.setTextSize(14);
        v.setTextColor(fg);
        v.setSingleLine(true);
        v.setTypeface(bold ? Typeface.DEFAULT_BOLD : Typeface.DEFAULT);
        v.setPadding(dp(14), dp(6), dp(14), dp(6));
        GradientDrawable d = new GradientDrawable();
        d.setColor(fill);
        d.setStroke(dp(line == fill ? 1 : 2), line);
        d.setCornerRadius(dp(16));
        v.setBackground(d);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.setMarginEnd(dp(8));
        v.setLayoutParams(lp);
        return v;
    }

    private void selectTab(String name) {
        if (name.equalsIgnoreCase(currentTab)) {
            return;
        }
        Core.run("selectTab", Core.args("name", name));
        message = "";
        refresh();
    }

    /** Swipe on the list: the next (+1) or previous (-1) tab. */
    private void cycleTab(int step) {
        int n = tabs.length();
        if (n < 2) {
            return;
        }
        int i = 0;
        for (int k = 0; k < n; k++) {
            if (tabs.optJSONObject(k).optString("name").equalsIgnoreCase(currentTab)) {
                i = k;
            }
        }
        selectTab(tabs.optJSONObject(((i + step) % n + n) % n).optString("name"));
    }

    /** Ask for a name and add a tab; then show it, or move the project {@code moveKey} into it. */
    private void newTab(String moveKey) {
        EditText input = new EditText(this);
        input.setSingleLine(true);
        input.setHint("Games, Tools, Work\u2026");
        new AlertDialog.Builder(this)
                .setTitle("New tab")
                .setMessage("Projects moved into a tab leave Main. Each tab is checked for updates on its own.")
                .setView(padded(input))
                .setPositiveButton("Add", (d, w) -> {
                    JSONObject r = Core.run("addTab", Core.args("name", input.getText().toString()));
                    if (!r.optBoolean("ok")) {
                        show(r);
                        return;
                    }
                    String name = r.optString("name");
                    if (moveKey != null) {
                        show(Core.run("moveToTab", Core.args("name", name, "keys", moveKey)));
                    } else {
                        Core.run("selectTab", Core.args("name", name));
                        message = "Tab " + name + " added. Open a project and choose Move to tab to fill it.";
                        refresh();
                    }
                })
                .setNegativeButton("Cancel", null)
                .show();
        input.requestFocus();
    }

    private void showTabMenu(String name) {
        if (name.isEmpty()) {
            new AlertDialog.Builder(this)
                    .setTitle("Main")
                    .setItems(new String[] {"Check this tab", "Check all projects (every tab)", "New tab\u2026"}, (d, which) -> {
                        if (which == 0) {
                            selectTab("");
                            startCheck(null, false);
                        } else if (which == 1) {
                            startCheck(null, true);
                        } else {
                            newTab(null);
                        }
                    })
                    .show();
            return;
        }
        String[] items = {"Check this tab", "Rename\u2026", "Color\u2026", "Move left", "Move right", "Delete tab\u2026"};
        new AlertDialog.Builder(this)
                .setTitle(name)
                .setItems(items, (d, which) -> {
                    switch (which) {
                        case 0:
                            selectTab(name);
                            startCheck(null, false);
                            break;
                        case 1: {
                            EditText input = new EditText(this);
                            input.setSingleLine(true);
                            input.setText(name);
                            input.selectAll();
                            new AlertDialog.Builder(this)
                                    .setTitle("Rename tab")
                                    .setView(padded(input))
                                    .setPositiveButton("Rename", (d2, w) -> show(Core.run("renameTab", Core.args("name", name, "new", input.getText().toString()))))
                                    .setNegativeButton("Cancel", null)
                                    .show();
                            break;
                        }
                        case 2:
                            showTabColors(name);
                            break;
                        case 3:
                        case 4:
                            Core.run("shiftTab", Core.args("name", name, "delta", which == 3 ? -1 : 1));
                            refresh();
                            break;
                        default:
                            confirm("Delete the tab " + name + "?", "Its projects go back to Main; only the tab goes.", "Delete",
                                    () -> show(Core.run("deleteTab", Core.args("name", name))));
                    }
                })
                .show();
    }

    private void showTabColors(String name) {
        JSONObject about = Core.run("about", null);
        JSONArray names = about.optJSONArray("tagColorNames");
        JSONArray rgb = about.optJSONArray("tabColors");
        int n = names == null ? 0 : names.length();
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(16), dp(8), dp(16), dp(8));
        AlertDialog dlg = new AlertDialog.Builder(this).setTitle("Color of " + name).setView(scroll(box)).setNegativeButton("Cancel", null).create();
        for (int i = 0; i < n; i++) {
            int c = 0xff000000 | (rgb == null ? 0x4A5568 : rgb.optInt(i, 0x4A5568));
            TextView v = tabPill(names.optString(i), c, c, 0xffffffff, false);
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            lp.setMargins(0, dp(4), 0, dp(4));
            v.setLayoutParams(lp);
            v.setPadding(dp(16), dp(10), dp(16), dp(10));
            int slot = i;
            v.setOnClickListener(x -> {
                dlg.dismiss();
                Core.run("tabColor", Core.args("name", name, "color", slot));
                refresh();
            });
            box.addView(v);
        }
        dlg.show();
    }

    private void showMoveDialog(JSONObject r) {
        String key = r.optString("key");
        String now = r.optString("tab");
        List<String> labels = new ArrayList<>();
        List<String> names = new ArrayList<>();
        labels.add("Main");
        names.add("");
        for (int i = 1; i < tabs.length(); i++) {
            String n = tabs.optJSONObject(i).optString("name");
            labels.add(n);
            names.add(n);
        }
        labels.add("New tab\u2026");
        int sel = 0;
        for (int i = 0; i < names.size(); i++) {
            if (names.get(i).equalsIgnoreCase(now)) {
                sel = i;
            }
        }
        new AlertDialog.Builder(this)
                .setTitle("Move " + r.optString("title") + " to")
                .setSingleChoiceItems(labels.toArray(new String[0]), sel, (d, which) -> {
                    d.dismiss();
                    if (which == names.size()) {
                        newTab(key);
                    } else {
                        show(Core.run("moveToTab", Core.args("name", names.get(which), "keys", key)));
                    }
                })
                .show();
    }

    // -------------------------------------------------------------------------
    // Drag and drop: tap and hold a project, then drop it between two others or onto a tab
    // -------------------------------------------------------------------------
    private void startRowDrag(View row, JSONObject r) {
        dragKey = r.optString("key");
        dragTab = r.optString("tab");
        row.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
        ClipData clip = ClipData.newPlainText("RepoRoost project", dragKey);
        if (!row.startDragAndDrop(clip, new NameShadow(row, r.optString("title")), dragKey, 0)) {
            dragKey = null;
            return;
        }
        status.setText("Drop " + r.optString("title") + " between two projects to move it there, or on a tab to move it into that tab.");
        refreshDragLook();
    }

    /** Where a drop at height y (in the list) would land: an index into the rows (0..count), or -1. */
    private int dropIndexAt(float y) {
        int n = adapter.getCount();
        if (n == 0) {
            return -1;
        }
        int pos = listView.pointToPosition(listView.getWidth() / 2, (int) y);
        if (pos == ListView.INVALID_POSITION) {
            View last = listView.getChildAt(listView.getChildCount() - 1);
            if (last != null && y >= last.getBottom()) {
                return listView.getLastVisiblePosition() + 1; // under the last row
            }
            return dropIndex;
        }
        View child = listView.getChildAt(pos - listView.getFirstVisiblePosition());
        return child != null && y > child.getTop() + child.getHeight() / 2f ? pos + 1 : pos;
    }

    private void setDropIndex(int i) {
        if (i != dropIndex) {
            dropIndex = i;
            refreshDragLook();
        }
    }

    /** The dragged row is faded; a line marks where it would land (above a row, or under the last). */
    private void applyDragLook(View row, int pos, String key) {
        int n = adapter.getCount();
        Drawable line = null;
        if (dragKey != null && pos == dropIndex) {
            line = new DropLine(false);
        } else if (dragKey != null && pos == n - 1 && dropIndex == n) {
            line = new DropLine(true);
        }
        row.setForeground(line);
        row.setAlpha(key.equals(dragKey) ? 0.35f : 1f);
    }

    private void refreshDragLook() {
        int first = listView.getFirstVisiblePosition();
        for (int i = 0; i < listView.getChildCount(); i++) {
            int pos = first + i;
            if (pos < adapter.rows.size()) {
                applyDragLook(listView.getChildAt(i), pos, adapter.rows.get(pos).optString("key"));
            }
        }
    }

    private void stopAutoScroll() {
        autoScroll = 0;
        ui.removeCallbacks(scroller);
    }

    private void dropOnList() {
        String key = dragKey;
        int i = dropIndex;
        int n = adapter.rows.size();
        if (key == null || i < 0 || n == 0) {
            return;
        }
        int from = -1;
        for (int k = 0; k < n; k++) {
            if (adapter.rows.get(k).optString("key").equals(key)) {
                from = k;
            }
        }
        if (from >= 0 && (i == from || i == from + 1)) {
            return; // dropped where it already is
        }
        boolean after = i >= n;
        String target = adapter.rows.get(after ? n - 1 : i).optString("key");
        JSONObject r = Core.run("reorder", Core.args("key", key, "target", target, "after", after));
        endDrag();
        show(r);
    }

    private void endDrag() {
        stopAutoScroll();
        if (dragKey == null && dropIndex < 0) {
            return;
        }
        dragKey = null;
        dropIndex = -1;
        refreshDragLook();
        if (!busy) {
            refresh(); // puts the status line back
        }
    }

    /** A tab pill (or "+", name null) takes dropped projects: it grows while one is over it. */
    private void acceptDrops(View pill, String name) {
        pill.setOnDragListener((v, e) -> {
            if (!(e.getLocalState() instanceof String)) {
                return false;
            }
            switch (e.getAction()) {
                case DragEvent.ACTION_DRAG_ENTERED:
                    v.animate().scaleX(1.15f).scaleY(1.15f).setDuration(120).start();
                    v.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK);
                    return true;
                case DragEvent.ACTION_DRAG_EXITED:
                case DragEvent.ACTION_DRAG_ENDED:
                    v.animate().scaleX(1f).scaleY(1f).setDuration(120).start();
                    return true;
                case DragEvent.ACTION_DROP: {
                    String key = (String) e.getLocalState();
                    String from = dragTab;
                    endDrag();
                    if (name == null) {
                        newTab(key);
                    } else if (name.equalsIgnoreCase(from)) {
                        toast("It is already in " + (name.isEmpty() ? "Main" : name) + ".");
                    } else {
                        show(Core.run("moveToTab", Core.args("name", name, "keys", key)));
                    }
                    return true;
                }
                default:
                    return true;
            }
        });
    }

    /** What follows the finger while dragging: a small pill with the project's name, held above the
     *  fingertip so the row or tab under the finger stays visible. */
    private final class NameShadow extends View.DragShadowBuilder {
        private final String text;
        private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint ink = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final int w, h, lift;

        NameShadow(View row, String title) {
            super(row);
            text = title.length() > 32 ? title.substring(0, 31) + "\u2026" : title;
            fill.setColor(dark ? 0xf04da3ff : 0xf02f6fbf);
            ink.setColor(0xffffffff);
            ink.setTextSize(dp(15));
            ink.setTypeface(Typeface.DEFAULT_BOLD);
            w = (int) ink.measureText(text) + dp(32);
            h = dp(40);
            lift = dp(28);
        }

        @Override
        public void onProvideShadowMetrics(Point size, Point touch) {
            size.set(w, h + lift);
            touch.set(w / 2, h + lift); // the finger sits under the pill
        }

        @Override
        public void onDrawShadow(Canvas c) {
            c.drawRoundRect(new RectF(0, 0, w, h), h / 2f, h / 2f, fill);
            Paint.FontMetrics fm = ink.getFontMetrics();
            c.drawText(text, dp(16), h / 2f - (fm.ascent + fm.descent) / 2f, ink);
        }
    }

    /** The line that shows where a dragged project would land. */
    private final class DropLine extends Drawable {
        private final boolean bottom;
        private final Paint paint = new Paint();

        DropLine(boolean bottom) {
            this.bottom = bottom;
            paint.setColor(dark ? 0xff4da3ff : 0xff2f6fbf);
        }

        @Override
        public void draw(Canvas c) {
            Rect r = getBounds();
            int h = dp(4);
            c.drawRect(r.left, bottom ? r.bottom - h : r.top, r.right, bottom ? r.bottom : r.top + h, paint);
        }

        @Override public void setAlpha(int alpha) { paint.setAlpha(alpha); }
        @Override public void setColorFilter(ColorFilter cf) { paint.setColorFilter(cf); }
        @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
    }

    private void fillFilter(JSONArray tags) {
        List<String> labels = new ArrayList<>();
        filterValues.clear();
        for (String[] f : FILTERS) {
            filterValues.add(f[0]);
            labels.add(f[1]);
        }
        for (int i = 0; tags != null && i < tags.length(); i++) {
            JSONArray t = tags.optJSONArray(i);
            filterValues.add("tag:" + t.optString(0));
            labels.add("Tag: " + t.optString(0) + " (" + t.optInt(1) + ")");
        }
        int sel = filterValues.indexOf(filter);
        if (sel < 0) {
            sel = 0;
            if (!filter.equals("all")) {
                filter = "all"; // the tag is gone
                ui.post(this::refresh);
            }
        }
        fillingFilter = true;
        ArrayAdapter<String> a = new ArrayAdapter<>(this, android.R.layout.simple_spinner_item, labels);
        a.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item);
        filterSpin.setAdapter(a);
        filterSpin.setSelection(sel, false);
        ui.post(() -> fillingFilter = false);
    }

    private final class RowAdapter extends BaseAdapter {
        List<JSONObject> rows = Collections.emptyList();

        @Override public int getCount() { return rows.size(); }
        @Override public Object getItem(int pos) { return rows.get(pos); }
        @Override public long getItemId(int pos) { return pos; }

        final class Holder {
            TextView name, release, statusText, sub;
            LinearLayout tags;
        }

        @Override
        public View getView(int pos, View view, ViewGroup parent) {
            Holder h;
            if (view == null) {
                LinearLayout row = new LinearLayout(MainActivity.this);
                row.setOrientation(LinearLayout.VERTICAL);
                row.setPadding(dp(16), dp(10), dp(16), dp(10));
                h = new Holder();
                LinearLayout top = new LinearLayout(MainActivity.this);
                top.setOrientation(LinearLayout.HORIZONTAL);
                h.name = new TextView(MainActivity.this);
                h.name.setTextSize(16);
                h.name.setTypeface(Typeface.DEFAULT_BOLD);
                h.name.setSingleLine(true);
                h.name.setEllipsize(TextUtils.TruncateAt.END);
                top.addView(h.name, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
                h.release = new TextView(MainActivity.this);
                h.release.setTextSize(14);
                h.release.setSingleLine(true);
                h.release.setPadding(dp(8), 0, 0, 0);
                top.addView(h.release);
                row.addView(top);
                h.statusText = new TextView(MainActivity.this);
                h.statusText.setTextSize(13);
                h.statusText.setMaxLines(2);
                h.statusText.setEllipsize(TextUtils.TruncateAt.END);
                row.addView(h.statusText);
                h.sub = new TextView(MainActivity.this);
                h.sub.setTextSize(12);
                h.sub.setSingleLine(true);
                h.sub.setEllipsize(TextUtils.TruncateAt.END);
                row.addView(h.sub);
                h.tags = new LinearLayout(MainActivity.this);
                h.tags.setOrientation(LinearLayout.HORIZONTAL);
                h.tags.setPadding(0, dp(4), 0, 0);
                row.addView(h.tags);
                row.setTag(h);
                view = row;
            } else {
                h = (Holder) view.getTag();
            }
            JSONObject r = rows.get(pos);
            String kind = r.optString("kind");
            int fg = dark ? 0xffe8eaed : 0xff1b1b1b;
            int bgColor = Color.TRANSPARENT;
            if (r.optBoolean("update")) {
                int[] c = (dark ? UPDATE_DARK : UPDATE_LIGHT)[Math.max(0, Math.min(updateColor, UPDATE_DARK.length - 1))];
                bgColor = 0xff000000 | c[0];
                fg = 0xff000000 | c[1];
            }
            view.setBackgroundColor(bgColor);
            applyDragLook(view, pos, r.optString("key"));
            h.name.setText(r.optString("name"));
            h.name.setTextColor(fg);
            h.release.setText(r.optString("release"));
            h.release.setTextColor(fg);
            h.statusText.setText(r.optString("status"));
            int statusColor = fg;
            if (kind.equals("error")) {
                statusColor = dark ? 0xffff8a80 : 0xffb00020;
            } else if (kind.equals("none")) {
                statusColor = subColor();
            }
            h.statusText.setTextColor(statusColor);
            String sub = r.optString("repo") + " · " + r.optString("source");
            String pub = r.optString("published");
            if (!pub.equals("-")) {
                sub += " · " + pub;
            }
            h.sub.setText(sub);
            h.sub.setTextColor(r.optBoolean("update") ? fg : subColor());
            fillTags(h.tags, r.optJSONArray("tags"));
            return view;
        }
    }

    private void fillTags(LinearLayout box, JSONArray tags) {
        box.removeAllViews();
        int n = tags == null ? 0 : tags.length();
        box.setVisibility(n == 0 ? View.GONE : View.VISIBLE);
        int shown = Math.min(n, 4);
        for (int i = 0; i < shown; i++) {
            JSONArray t = tags.optJSONArray(i);
            int[] c = TAG_COLORS[Math.abs(t.optInt(1)) % TAG_COLORS.length];
            box.addView(pill(t.optString(0), 0xff000000 | c[0], 0xff000000 | c[1]));
        }
        if (n > shown) {
            box.addView(pill("+" + (n - shown), dark ? 0xff3a3d42 : 0xffe1e1e1, dark ? 0xffe8eaed : 0xff1b1b1b));
        }
    }

    private TextView pill(String text, int bgColor, int fg) {
        TextView v = new TextView(this);
        v.setText(text);
        v.setTextSize(12);
        v.setTextColor(fg);
        v.setSingleLine(true);
        v.setPadding(dp(8), dp(1), dp(8), dp(2));
        GradientDrawable d = new GradientDrawable();
        d.setColor(bgColor);
        d.setCornerRadius(dp(10));
        v.setBackground(d);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.setMarginEnd(dp(4));
        v.setLayoutParams(lp);
        return v;
    }

    // -------------------------------------------------------------------------
    // Menu
    // -------------------------------------------------------------------------
    @Override
    public boolean onCreateOptionsMenu(Menu m) {
        menu = m;
        m.add(0, M_ADD, 0, "Add project").setIcon(R.drawable.ic_add).setShowAsAction(MenuItem.SHOW_AS_ACTION_ALWAYS);
        m.add(0, M_CHECK, 1, "Check for updates").setIcon(R.drawable.ic_refresh).setShowAsAction(MenuItem.SHOW_AS_ACTION_ALWAYS);
        m.add(0, M_SEEN_ALL, 2, "Mark all as seen");
        m.add(0, M_SORT, 3, "Sort by…");
        m.add(0, M_IMPORT, 4, "Import…");
        m.add(0, M_EXPORT, 5, "Export…");
        m.add(0, M_SETTINGS, 6, "Settings");
        m.add(0, M_ABOUT, 7, "About");
        updateMenu();
        return true;
    }

    private void updateMenu() {
        if (menu == null) {
            return;
        }
        MenuItem check = menu.findItem(M_CHECK);
        check.setTitle(busy && cancel != null ? "Stop" : "Check for updates");
        check.setIcon(busy && cancel != null ? R.drawable.ic_stop : R.drawable.ic_refresh);
        menu.findItem(M_ADD).setEnabled(!busy);
        menu.findItem(M_IMPORT).setEnabled(!busy);
    }

    @Override
    public boolean onOptionsItemSelected(MenuItem item) {
        switch (item.getItemId()) {
            case M_ADD:
                showAddDialog("");
                return true;
            case M_CHECK:
                if (busy && cancel != null) {
                    cancel.set(true);
                    status.setText("Stopping…");
                } else if (!busy) {
                    startCheck(null, false);
                }
                return true;
            case M_SEEN_ALL:
                confirm("Mark all as seen?", "Every update in the list counts as seen.", "Mark as seen",
                        () -> show(Core.run("markSeen", Core.args("keys", ""))));
                return true;
            case M_SORT:
                showSortDialog();
                return true;
            case M_IMPORT:
                startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"), REQ_IMPORT);
                return true;
            case M_EXPORT:
                if (adapter.getCount() == 0 && Core.run("view", Core.args("query", "", "filter", "all")).optInt("total") == 0) {
                    toast("There are no projects to export yet.");
                    return true;
                }
                startActivityForResult(new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/json")
                        .putExtra(Intent.EXTRA_TITLE, "reporoost-export-" + Core.now().substring(0, 10) + ".json"), REQ_EXPORT);
                return true;
            case M_SETTINGS:
                showSettingsDialog();
                return true;
            case M_ABOUT:
                showAbout();
                return true;
            default:
                return super.onOptionsItemSelected(item);
        }
    }

    // -------------------------------------------------------------------------
    // Actions
    // -------------------------------------------------------------------------
    private void setBusy(boolean b, String text) {
        busy = b;
        progress.setVisibility(b ? View.VISIBLE : View.GONE);
        if (text != null) {
            status.setText(text);
        }
        updateMenu();
    }

    /** Show an operation's message (if any) and refresh the list. */
    private void show(JSONObject r) {
        message = r.optString("message");
        if (!r.optBoolean("ok") && !message.isEmpty()) {
            alert("RepoRoost", message);
            message = "";
        }
        refresh();
    }

    /**
     * Check {@code keys}; when null, the tab shown, or with {@code everything} every project in every
     * tab. With no tabs of your own, Main holds everything, so checking it is a full check.
     */
    private void startCheck(List<String> keys, boolean everything) {
        if (busy || !Checker.running.compareAndSet(false, true)) {
            toast("A check is already running.");
            pull.setRefreshing(false);
            return;
        }
        AtomicBoolean stop = new AtomicBoolean();
        cancel = stop;
        boolean all = keys == null && (everything || (currentTab.isEmpty() && tabs.length() <= 1));
        String tab = all ? "" : currentTab;
        message = "";
        progress.setIndeterminate(false);
        progress.setProgress(0);
        setBusy(true, "Checking for updates…");
        bg.execute(() -> {
            Checker.Result r;
            try {
                r = Checker.run(this, keys, all ? null : (keys == null ? tab : ""), (done, total) -> ui.post(() -> {
                    if (!isDestroyed() && !stop.get()) {
                        progress.setMax(Math.max(total, 1));
                        progress.setProgress(done);
                        String where = all || keys != null || tabs.length() <= 1 ? "" : (tab.isEmpty() ? "Main" : tab) + ": ";
                        status.setText("Checking " + where + (done + 1) + " of " + total + "…");
                    }
                }), stop);
            } finally {
                Checker.running.set(false);
            }
            Checker.Result result = r;
            ui.post(() -> {
                if (isDestroyed()) {
                    return;
                }
                cancel = null;
                message = result.summary();
                pull.setRefreshing(false);
                setBusy(false, null);
                refresh();
            });
        });
    }

    private void showAddDialog(String text) {
        if (busy) {
            toast("Wait for the current task to finish.");
            return;
        }
        EditText input = new EditText(this);
        input.setHint("https://github.com/owner/repo");
        input.setSingleLine(true);
        input.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        input.setText(text);
        AlertDialog d = new AlertDialog.Builder(this)
                .setTitle("Add project")
                .setMessage("A GitHub, GitLab, Codeberg, Gitea or Forgejo link, or owner/repo for GitHub.")
                .setView(padded(input))
                .setPositiveButton("Add", (dlg, w) -> addProject(input.getText().toString()))
                .setNegativeButton("Cancel", null)
                .create();
        d.show();
        input.requestFocus();
    }

    private void addProject(String text) {
        if (text.trim().isEmpty()) {
            return;
        }
        message = "";
        progress.setIndeterminate(true);
        setBusy(true, "Adding " + text.trim() + "…");
        bg.execute(() -> {
            JSONObject r = Core.run("add", Core.args("text", text, "now", Core.now()));
            ui.post(() -> {
                if (isDestroyed()) {
                    return;
                }
                setBusy(false, null);
                if (r.optBoolean("ok")) {
                    search.setText("");
                    filter = "all";
                }
                show(r);
            });
        });
    }

    private void showProjectDialog(JSONObject r) {
        final String key = r.optString("key");
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(0, dp(8), 0, dp(8));
        StringBuilder info = new StringBuilder();
        String desc = r.optString("description");
        if (!desc.isEmpty()) {
            info.append(desc).append("\n\n");
        }
        info.append(r.optString("status")).append('\n');
        info.append("Release: ").append(r.optString("release")).append("   Published: ").append(r.optString("published")).append('\n');
        info.append(r.optString("repo")).append(" · ").append(r.optString("source")).append('\n');
        info.append("Last checked: ").append(r.optString("checked"));
        TextView infoView = new TextView(this);
        infoView.setText(info);
        infoView.setTextIsSelectable(true);
        infoView.setPadding(dp(24), 0, dp(24), dp(12));
        infoView.setTextColor(subColor());
        box.addView(infoView);

        AlertDialog d = new AlertDialog.Builder(this).setTitle(r.optString("title")).setView(scroll(box)).setNegativeButton("Close", null).create();
        List<String> labels = new ArrayList<>();
        List<Runnable> actions = new ArrayList<>();
        labels.add("Open release page");
        actions.add(() -> openUrl(r.optString("releaseUrl")));
        labels.add("Open repository");
        actions.add(() -> openUrl(r.optString("repoUrl")));
        if (r.optBoolean("update")) {
            labels.add("Mark as seen");
            actions.add(() -> show(Core.run("markSeen", Core.args("keys", key))));
        }
        labels.add("Check this project now");
        actions.add(() -> startCheck(Collections.singletonList(key), false));
        labels.add("Move to tab\u2026" + (r.optString("tab").isEmpty() ? "" : "  (" + r.optString("tab") + ")"));
        actions.add(() -> showMoveDialog(r));
        labels.add("Edit tags…");
        actions.add(() -> showTagsDialog(r));
        labels.add("Rename…");
        actions.add(() -> showRenameDialog(r));
        labels.add(r.optBoolean("favorite") ? "Remove from favorites" : "Add to favorites");
        actions.add(() -> show(Core.run("favorite", Core.args("key", key))));
        labels.add("Remove from the list…");
        actions.add(() -> confirm("Remove " + r.optString("title") + "?", "It is removed from RepoRoost (nothing changes on the server).", "Remove",
                () -> show(Core.run("remove", Core.args("key", key)))));
        TypedValue ripple = new TypedValue();
        getTheme().resolveAttribute(android.R.attr.selectableItemBackground, ripple, true);
        for (int i = 0; i < labels.size(); i++) {
            TextView item = new TextView(this);
            item.setText(labels.get(i));
            item.setTextSize(16);
            item.setTextColor(dark ? 0xffe8eaed : 0xff1b1b1b); // full-strength text: these are actions, not notes
            item.setPadding(dp(24), dp(12), dp(24), dp(12));
            item.setBackgroundResource(ripple.resourceId);
            Runnable action = actions.get(i);
            item.setOnClickListener(v -> {
                d.dismiss();
                action.run();
            });
            box.addView(item);
        }
        d.show();
    }

    private void showTagsDialog(JSONObject r) {
        JSONArray tags = r.optJSONArray("tags");
        StringBuilder s = new StringBuilder();
        for (int i = 0; tags != null && i < tags.length(); i++) {
            if (s.length() > 0) {
                s.append(", ");
            }
            s.append(tags.optJSONArray(i).optString(0));
        }
        EditText input = new EditText(this);
        input.setHint("games, tools, emulators");
        input.setText(s);
        input.setSelection(input.getText().length());
        new AlertDialog.Builder(this)
                .setTitle("Tags of " + r.optString("title"))
                .setMessage("Separate tags with commas.")
                .setView(padded(input))
                .setPositiveButton("Save", (dlg, w) -> show(Core.run("setTags", Core.args("key", r.optString("key"), "text", input.getText().toString()))))
                .setNegativeButton("Cancel", null)
                .show();
    }

    private void showRenameDialog(JSONObject r) {
        EditText input = new EditText(this);
        input.setSingleLine(true);
        input.setText(r.optString("title"));
        input.selectAll();
        new AlertDialog.Builder(this)
                .setTitle("Rename")
                .setMessage("Leave empty to use the project's own name again.")
                .setView(padded(input))
                .setPositiveButton("Save", (dlg, w) -> show(Core.run("rename", Core.args("key", r.optString("key"), "text", input.getText().toString()))))
                .setNegativeButton("Cancel", null)
                .show();
    }

    private void showSortDialog() {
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
        new AlertDialog.Builder(this)
                .setTitle("Sort by")
                .setSingleChoiceItems(labels, sel, (dlg, which) -> {
                    dlg.dismiss();
                    Core.run("setSettings", Core.args("sortCol", cols[which], "sortAsc", asc[which]));
                    refresh();
                })
                .show();
    }

    private void showSettingsDialog() {
        JSONObject s = Core.run("getSettings", null);
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(24), dp(8), dp(24), 0);

        box.addView(label("GitHub token (optional)"));
        EditText token = new EditText(this);
        token.setSingleLine(true);
        token.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        token.setHint("ghp_… or github_pat_…");
        token.setText(Core.prefs(this).getString("token", ""));
        box.addView(token);
        box.addView(note("Raises GitHub's limit from 60 to 5,000 checks an hour. A token without any scopes is enough. "
                + "It is kept in this app's private storage and never exported."));

        CheckBox onLaunch = new CheckBox(this);
        onLaunch.setText("Check for updates when the app opens");
        onLaunch.setChecked(s.optBoolean("checkOnLaunch", true));
        box.addView(onLaunch);
        CheckBox topics = new CheckBox(this);
        topics.setText("Give new projects their topics as tags");
        topics.setChecked(s.optBoolean("topicsAsTags"));
        box.addView(topics);

        box.addView(label("Check in the background"));
        Spinner interval = spinner(INTERVAL_TEXT);
        int hours = Core.prefs(this).getInt("interval", 0);
        for (int i = 0; i < INTERVAL_HOURS.length; i++) {
            if (INTERVAL_HOURS[i] == hours) {
                interval.setSelection(i);
            }
        }
        box.addView(interval);
        box.addView(note("Sends a notification when new releases are found. Android decides the exact time, to save battery."));

        box.addView(label("Theme"));
        Spinner theme = spinner(THEME_TEXT);
        String themeNow = Core.prefs(this).getString("theme", "system");
        for (int i = 0; i < THEME_VALUES.length; i++) {
            if (THEME_VALUES[i].equals(themeNow)) {
                theme.setSelection(i);
            }
        }
        box.addView(theme);

        box.addView(label("Highlight colour for updates"));
        JSONArray names = s.optJSONArray("updateColorNames");
        String[] colorNames = new String[names == null ? 0 : names.length()];
        for (int i = 0; i < colorNames.length; i++) {
            colorNames[i] = names.optString(i);
        }
        Spinner color = spinner(colorNames);
        color.setSelection(Math.min(s.optInt("updateColor"), Math.max(colorNames.length - 1, 0)));
        box.addView(color);

        new AlertDialog.Builder(this)
                .setTitle("Settings")
                .setView(scroll(box))
                .setPositiveButton("Save", (dlg, w) -> {
                    int h = INTERVAL_HOURS[interval.getSelectedItemPosition()];
                    Core.prefs(this).edit().putString("token", token.getText().toString().trim()).putInt("interval", h).apply();
                    Core.run("setToken", Core.args("token", token.getText().toString().trim()));
                    show(Core.run("setSettings", Core.args("checkOnLaunch", onLaunch.isChecked(), "topicsAsTags", topics.isChecked(),
                            "updateColor", color.getSelectedItemPosition())));
                    CheckJob.schedule(this, h);
                    if (h > 0 && Build.VERSION.SDK_INT >= 33
                            && checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                        requestPermissions(new String[] {android.Manifest.permission.POST_NOTIFICATIONS}, REQ_NOTIFY);
                    }
                    loadSettings();
                    String newTheme = THEME_VALUES[theme.getSelectedItemPosition()];
                    if (!newTheme.equals(themeNow)) {
                        Core.prefs(this).edit().putString("theme", newTheme).apply();
                        recreate(); // the new theme applies when the screen is rebuilt
                        return;
                    }
                    refresh();
                })
                .setNegativeButton("Cancel", null)
                .show();
    }

    private void showAbout() {
        JSONObject a = Core.run("about", null);
        TextView t = new TextView(this);
        t.setText(a.optString("name") + " " + a.optString("version") + " for Android\n\n"
                + "New releases from the projects you follow: GitHub, GitLab, Codeberg, Gitea, Forgejo and self-hosted servers.\n\n"
                + "A fork of GitHub Release Tracker by santosasarno-code.\n\n" + a.optString("url"));
        t.setPadding(dp(24), dp(16), dp(24), 0);
        t.setTextIsSelectable(true);
        new AlertDialog.Builder(this)
                .setTitle("About")
                .setView(t)
                .setPositiveButton("OK", null)
                .setNeutralButton("Website", (dlg, w) -> openUrl(a.optString("url")))
                .show();
    }

    // -------------------------------------------------------------------------
    // Import / export (Storage Access Framework: no storage permission needed)
    // -------------------------------------------------------------------------
    @Override
    protected void onActivityResult(int req, int result, Intent data) {
        super.onActivityResult(req, result, data);
        if (result != RESULT_OK || data == null || data.getData() == null) {
            return;
        }
        Uri uri = data.getData();
        if (req == REQ_IMPORT) {
            setBusy(true, "Reading the file…");
            progress.setIndeterminate(true);
            bg.execute(() -> {
                String text = null;
                JSONObject r;
                try (InputStream in = getContentResolver().openInputStream(uri)) {
                    ByteArrayOutputStream out = new ByteArrayOutputStream();
                    byte[] buf = new byte[64 * 1024];
                    int n;
                    while (in != null && (n = in.read(buf)) > 0) {
                        out.write(buf, 0, n);
                        if (out.size() > MAX_IMPORT_BYTES) {
                            throw new IllegalStateException("The file is larger than 5 MB.");
                        }
                    }
                    text = new String(out.toByteArray(), StandardCharsets.UTF_8);
                    r = Core.run("import", Core.args("text", text, "mode", "preview"));
                } catch (Exception e) {
                    r = Core.args("ok", false, "message", "Could not read the file: " + e.getMessage());
                }
                JSONObject preview = r;
                String fileText = text;
                ui.post(() -> {
                    if (isDestroyed()) {
                        return;
                    }
                    setBusy(false, null);
                    refresh(); // back to the normal status line (also if the import is cancelled)
                    if (preview.optBoolean("ok")) {
                        askImportMode(fileText, preview);
                    } else {
                        show(preview);
                    }
                });
            });
        } else if (req == REQ_EXPORT) {
            JSONObject r = Core.run("export", Core.args("now", Core.now()));
            if (!r.optBoolean("ok")) {
                show(r);
                return;
            }
            try (OutputStream out = getContentResolver().openOutputStream(uri, "wt")) {
                if (out == null) {
                    throw new IllegalStateException("no file");
                }
                out.write(r.optString("text").getBytes(StandardCharsets.UTF_8));
                message = "Exported " + r.optInt("count") + " projects with their tags, tag colours and auto-tag rules. The token is not included.";
                refresh();
            } catch (Exception e) {
                alert("Export", "Could not write the file: " + e.getMessage());
            }
        }
    }

    /** Merge or Replace, like the Windows app's Import. */
    private void askImportMode(String text, JSONObject preview) {
        int projects = preview.optInt("projects");
        int rules = preview.optInt("rules");
        int skipped = preview.optInt("skipped");
        StringBuilder found = new StringBuilder("The file has ").append(projects).append(projects == 1 ? " project" : " projects");
        if (rules > 0) {
            found.append(" and ").append(rules).append(rules == 1 ? " auto-tag rule" : " auto-tag rules");
        }
        int tabCount = preview.optInt("tabs");
        if (tabCount > 0) {
            found.append(" and ").append(tabCount).append(tabCount == 1 ? " tab" : " tabs");
        }
        found.append('.');
        if (skipped > 0) {
            found.append(" (").append(skipped).append(" invalid or duplicate entries will be skipped.)");
        }
        found.append("\n\nMerge: keep your list and add the new projects, tags, colours, rules and tabs.")
                .append("\n\nReplace: discard your current list and use this file instead.");
        new AlertDialog.Builder(this)
                .setTitle("Import")
                .setMessage(found)
                .setPositiveButton("Merge", (d, w) -> runImport(text, "merge"))
                .setNeutralButton("Replace", (d, w) -> confirm("Replace your list?",
                        "Your current list of projects is discarded and the file's list is used instead. This cannot be undone "
                                + "(use Export first if you want a copy).",
                        "Replace", () -> runImport(text, "replace")))
                .setNegativeButton("Cancel", null)
                .show();
    }

    private void runImport(String text, String mode) {
        message = "";
        progress.setIndeterminate(true);
        setBusy(true, "Importing…");
        bg.execute(() -> {
            JSONObject r = Core.run("import", Core.args("text", text, "mode", mode));
            ui.post(() -> {
                if (!isDestroyed()) {
                    setBusy(false, null);
                    if (r.optBoolean("ok") && mode.equals("replace")) {
                        search.setText("");
                        filter = "all";
                    }
                    show(r);
                }
            });
        });
    }

    // -------------------------------------------------------------------------
    // Small helpers
    // -------------------------------------------------------------------------
    private void openUrl(String url) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
        } catch (ActivityNotFoundException e) {
            toast("No app can open " + url);
        }
    }

    private void toast(String text) {
        Toast.makeText(this, text, Toast.LENGTH_SHORT).show();
    }

    private void alert(String title, String text) {
        new AlertDialog.Builder(this).setTitle(title).setMessage(text).setPositiveButton("OK", null).show();
    }

    private void confirm(String title, String text, String yes, Runnable action) {
        new AlertDialog.Builder(this).setTitle(title).setMessage(text)
                .setPositiveButton(yes, (d, w) -> action.run())
                .setNegativeButton("Cancel", null)
                .show();
    }

    private View padded(View v) {
        LinearLayout box = new LinearLayout(this);
        box.setPadding(dp(20), dp(4), dp(20), 0);
        box.addView(v, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        return box;
    }

    private ScrollView scroll(View v) {
        ScrollView s = new ScrollView(this);
        s.addView(v);
        return s;
    }

    private TextView label(String text) {
        TextView t = new TextView(this);
        t.setText(text);
        t.setTextSize(14);
        t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setPadding(0, dp(14), 0, 0);
        return t;
    }

    private TextView note(String text) {
        TextView t = new TextView(this);
        t.setText(text);
        t.setTextSize(12);
        t.setTextColor(subColor());
        t.setPadding(0, 0, 0, dp(6));
        return t;
    }

    private Spinner spinner(String[] items) {
        Spinner sp = new Spinner(this);
        ArrayAdapter<String> a = new ArrayAdapter<>(this, android.R.layout.simple_spinner_item, items);
        a.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item);
        sp.setAdapter(a);
        return sp;
    }
}

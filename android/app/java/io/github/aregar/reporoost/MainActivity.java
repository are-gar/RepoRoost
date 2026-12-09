package io.github.aregar.reporoost;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Typeface;
import android.graphics.drawable.BitmapDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.InsetDrawable;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.net.Uri;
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
import android.view.KeyEvent;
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
    static final int REQ_NOTIFY = 3;
    private static final int MAX_IMPORT_BYTES = 5 * 1024 * 1024;

    private static final int M_ADD = 1, M_CHECK = 2, M_SEEN_ALL = 3, M_SORT = 4, M_IMPORT = 5, M_EXPORT = 6, M_SETTINGS = 7, M_ABOUT = 8, M_ALLTABS = 9;

    /** The status filters of reporoost-core (STATUS_FILTERS), plus "No tags". Tags are added after them. */
    private static final String[][] FILTERS = {
        {"all", "Any status"}, {"favorite", "★ Favorites"}, {"update", "Updates available"}, {"error", "Errors"},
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
        {0x1a2a44, 0xd6e6ff}, {0x1e4a2c, 0xc8f5d2}, {0x4d4210, 0xffe9a6}, {0x1d3b5e, 0xcfe3ff}, {0x16484a, 0xc4f1ec}, {0x3a2c5c, 0xe2d6ff},
        {0x57203f, 0xffd3ec}, {0x5a3214, 0xffd9bd}, {0x5a1f26, 0xffd0d6}, {0x3f4248, 0xf0f1f3},
    };
    private static final int[][] UPDATE_LIGHT = {
        {0xedf4fd, 0x1b1b1b}, {0xd8f5dd, 0x1b1b1b}, {0xfff3cd, 0x1b1b1b}, {0xdbeafe, 0x1b1b1b}, {0xd3f3ef, 0x1b1b1b}, {0xebe3fb, 0x1b1b1b},
        {0xfbe0ef, 0x1b1b1b}, {0xfde4d0, 0x1b1b1b}, {0xfbdcdf, 0x1b1b1b}, {0xe6e8eb, 0x1b1b1b},
    };

    private final ExecutorService bg = Executors.newSingleThreadExecutor();
    /** Server mode: one thread for the server calls, so they run in the order they were made. */
    private final ExecutorService net = Executors.newSingleThreadExecutor();
    /** The last list the server sent (server mode: settings shown in menus come from it). */
    private JSONObject lastView = new JSONObject();
    private boolean viewRunning, viewPending;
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
    /** The redesign's colours for the theme in use (see Look). */
    Look look;
    private String themeName = "system";
    /** "New releases" is shown: every project with an update, from every tab. */
    private boolean allNew;
    /** "All projects" is shown: every project from every tab, as a filter. The tab shown stays
     *  selected underneath, and projects added now go to Main (as from New releases). */
    private boolean allTabs;
    private int allUpdates;
    private boolean hasToken;
    private int updateColor;
    /** The tab strip under the search bar (or the sidebar in landscape), and the tabs it shows (from
     *  the last refresh; Main first). tabScroll is a HorizontalScrollView, or a ScrollView in landscape. */
    private LinearLayout tabBox;
    private ViewGroup tabScroll;
    /**
     * Landscape (handhelds such as Retroid Pocket and AYN Odin, a phone on its side): the tabs and the
     * status line in a navy sidebar beside the list, and the details sheet from the right edge.
     */
    private boolean side;
    /** The details sheet shown, and its project (reopened in the other layout when the screen turns). */
    private android.app.Dialog sheet;
    private JSONObject sheetRow;
    /** In landscape the app bar is hidden; its buttons sit at the top of the sidebar. */
    private android.widget.ImageView sideAdd, sideCheck, sideMore;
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
        Remote.load(this);
        JSONObject r = Core.open(this);
        String msg = r.optString("message");
        if (!msg.isEmpty()) {
            alert("Project list", msg);
        }
        loadSettings();
        handleIntent(getIntent());
        refresh();
        if (state == null && needsWelcome()) {
            showWelcome();
            return; // nothing to check yet
        }
        // in server mode the server checks on its own schedule
        if (!Remote.on() && state == null && Core.run("getSettings", null).optBoolean("checkOnLaunch", true) && Core.run("view", Core.args("query", "", "filter", "all")).optInt("allTotal") > 0) {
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
        net.shutdown();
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
        themeName = theme;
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
        look = Look.of(theme, dark);
    }

    /** The rooster before the title in the top bar. */
    // -------------------------------------------------------------------------
    // Welcome (first start)
    // -------------------------------------------------------------------------
    private static final String PREF_WELCOMED = "welcomed";
    /** The Welcome page while it is open. */
    private android.app.Dialog welcome;

    /** A fresh install: never welcomed, not connected to a server, and no projects on the phone.
     *  Someone updating from an older version with a list of their own is not asked. */
    private boolean needsWelcome() {
        if (Core.prefs(this).getBoolean(PREF_WELCOMED, false)) {
            return false;
        }
        boolean fresh = !Remote.on() && Core.run("view", Core.args("query", "", "filter", "all")).optInt("allTotal") == 0;
        if (!fresh) {
            welcomed(); // an existing user: never ask
        }
        return fresh;
    }

    private void welcomed() {
        Core.prefs(this).edit().putBoolean(PREF_WELCOMED, true).apply();
    }

    /**
     * The Welcome page on the first start: use the list of an existing RepoRoost server (the Docker
     * web version), or use the app on its own with a list on this phone. Full screen, navy, with the
     * rooster; either choice can be changed later in Settings > Server.
     */
    void showWelcome() {
        android.app.Dialog d = new android.app.Dialog(this, android.R.style.Theme_DeviceDefault_NoActionBar);
        welcome = d;
        d.setCancelable(false);
        android.util.DisplayMetrics dm = getResources().getDisplayMetrics();
        // sideways (handhelds): the welcome on the left, the two choices on the right, all on one screen
        boolean wide = dm.widthPixels > dm.heightPixels;

        LinearLayout intro = new LinearLayout(this);
        intro.setOrientation(LinearLayout.VERTICAL);
        intro.setGravity(Gravity.CENTER_HORIZONTAL);
        android.widget.ImageView logo = new android.widget.ImageView(this);
        logo.setImageResource(R.drawable.logo);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(dp(wide ? 80 : 112), dp(wide ? 80 : 112));
        lp.bottomMargin = dp(wide ? 12 : 18);
        intro.addView(logo, lp);
        TextView title = text("Welcome!", wide ? 26 : 30, look.barFg, true);
        title.setGravity(Gravity.CENTER);
        intro.addView(title);
        TextView sub = text("RepoRoost tells you when the projects you follow on GitHub, GitLab, Codeberg, Gitea "
                + "and Forgejo publish a new release.\n\nDo you already run a RepoRoost server (the Docker version)?", 15, look.barMuted, false);
        sub.setSingleLine(false);
        sub.setGravity(Gravity.CENTER);
        sub.setLineSpacing(0, 1.2f);
        sub.setPadding(0, dp(10), 0, wide ? 0 : dp(26));
        intro.addView(sub);

        LinearLayout choices = new LinearLayout(this);
        choices.setOrientation(LinearLayout.VERTICAL);
        TextView sync = welcomeButton("Sync with my RepoRoost server",
                "Show and change the server's list here. The server checks for updates on its own schedule.", true);
        TextView solo = welcomeButton("Use the app on its own",
                "Keep a list on this phone. Add projects with +, share a link from your browser, or import a list.", false);
        LinearLayout.LayoutParams bp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        bp.bottomMargin = dp(12);
        choices.addView(sync, bp);
        choices.addView(solo, new LinearLayout.LayoutParams(bp));
        TextView later = text("You can change this any time in Settings \u2192 Server.", 13, look.barMuted, false);
        later.setSingleLine(false);
        later.setGravity(Gravity.CENTER);
        later.setPadding(0, dp(10), 0, 0);
        choices.addView(later);

        LinearLayout box = new LinearLayout(this);
        box.setOrientation(wide ? LinearLayout.HORIZONTAL : LinearLayout.VERTICAL);
        box.setGravity(Gravity.CENTER);
        box.setPadding(dp(28), dp(wide ? 20 : 36), dp(28), dp(wide ? 20 : 28));
        if (wide) {
            LinearLayout.LayoutParams half = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
            half.setMarginEnd(dp(28));
            box.addView(intro, half);
            box.addView(choices, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        } else {
            box.addView(intro);
            box.addView(choices, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        }

        sync.setOnClickListener(v -> {
            d.dismiss();
            // Back in the server dialog returns here; connecting ends the welcome
            Dialogs.showServer(this, this::showWelcome);
        });
        solo.setOnClickListener(v -> {
            welcomed();
            d.dismiss();
            message = "Welcome! Tap + to add a project, or share a link to RepoRoost from your browser.";
            refresh();
        });

        // centred, at most 480 dp wide (900 sideways), scrolling on small screens
        LinearLayout centre = new LinearLayout(this);
        centre.setGravity(Gravity.CENTER);
        centre.addView(box, new LinearLayout.LayoutParams(Math.min(dm.widthPixels, dp(wide ? 900 : 480)), ViewGroup.LayoutParams.WRAP_CONTENT));
        ScrollView sv = new ScrollView(this);
        noFocusShade(sv);
        sv.setFillViewport(true);
        sv.setBackgroundColor(look.bar);
        sv.addView(centre, new ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        d.setContentView(sv);
        android.view.Window w = d.getWindow();
        if (w != null) {
            w.setStatusBarColor(look.bar);
            w.setNavigationBarColor(look.bar);
        }
        d.show();
        if (!listView.isInTouchMode()) {
            sync.requestFocus(); // a controller starts on the first choice
        }
    }

    /** A big choice on the Welcome page: a bold first line and an explanation under it. */
    private TextView welcomeButton(String head, String explain, boolean primary) {
        TextView b = new TextView(this);
        android.text.SpannableStringBuilder sb = new android.text.SpannableStringBuilder(head);
        sb.setSpan(new android.text.style.StyleSpan(Typeface.BOLD), 0, head.length(), 0);
        sb.setSpan(new android.text.style.RelativeSizeSpan(1.15f), 0, head.length(), 0);
        sb.append("\n").append(explain);
        b.setText(sb);
        b.setTextSize(14);
        b.setLineSpacing(0, 1.15f);
        b.setTextColor(primary ? look.accentFg : look.barFg);
        b.setPadding(dp(18), dp(14), dp(18), dp(14));
        b.setBackground(primary ? round(look.accent, 0, 16) : round(0x1affffff, 0x40ffffff, 16));
        b.setFocusable(true);
        b.setClickable(true);
        focusRing(b, 16, look.barFg);
        return b;
    }

    private void showLogo() {
        if (getActionBar() == null) {
            return;
        }
        int size = dp(30);
        // the launcher icon is adaptive (not a bitmap); the bar uses the rounded square instead
        Bitmap src = BitmapFactory.decodeResource(getResources(), R.drawable.logo);
        if (src == null) {
            return;
        }
        BitmapDrawable icon = new BitmapDrawable(getResources(), Bitmap.createScaledBitmap(src, size, size, true));
        getActionBar().setLogo(new InsetDrawable(icon, 0, 0, dp(12), 0));
        getActionBar().setDisplayUseLogoEnabled(true);
        getActionBar().setDisplayShowHomeEnabled(true);
    }

    void loadSettings() {
        if (!Remote.on()) {
            updateColor = Core.run("getSettings", null).optInt("updateColor", 0);
        } // server mode: from each list the server sends (applyView)
    }

    /**
     * Run an operation and hand its answer to {@code done} (may be null). Locally right away; in
     * server mode on the network thread, then {@code done} on the UI thread.
     */
    void call(String op, JSONObject args, java.util.function.Consumer<JSONObject> done) {
        if (!Remote.on()) {
            JSONObject r = Core.run(op, args);
            if (done != null) {
                done.accept(r);
            }
            return;
        }
        net.execute(() -> {
            JSONObject r = Core.run(op, args);
            if (done != null) {
                ui.post(() -> {
                    if (!isDestroyed()) {
                        done.accept(r);
                    }
                });
            }
        });
    }

    /** Run an operation, then show its message and refresh the list. */
    void act(String op, JSONObject args) {
        call(op, args, this::show);
    }

    /** Settings > Server: connected or disconnected. */
    void serverChanged(String msg) {
        welcomed(); // connected or disconnected: the Welcome page is never needed again
        message = msg == null ? "" : msg;
        Core.prefs(this).edit().remove(CheckJob.P_SERVER_SEEN).apply();
        lastView = new JSONObject();
        loadSettings();
        refresh();
    }

    private boolean searchAllTabsOn() {
        return Remote.on() ? lastView.optBoolean("searchAllTabs") : Core.run("getSettings", null).optBoolean("searchAllTabs");
    }

    int dp(float v) {
        return Math.round(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v, getResources().getDisplayMetrics()));
    }

    private int subColor() {
        return look.muted;
    }

    /** A rounded rectangle: fill, optional outline (0 = none), corner radius in dp. */
    GradientDrawable round(int fill, int stroke, float radius) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(fill);
        if (stroke != 0) {
            d.setStroke(dp(1), stroke);
        }
        d.setCornerRadius(dp(radius));
        return d;
    }

    /** The focus outline (D-pad / controller): marigold in the dark themes, magenta in light. */
    GradientDrawable ring(float radius) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(Color.TRANSPARENT);
        d.setStroke(dp(3), dark ? look.accent : look.badge);
        d.setCornerRadius(dp(radius));
        return d;
    }

    /**
     * A scroll view can take the focus itself (with a D-pad, when nothing in it does yet); Android then
     * shades all of it grey. The buttons inside have their own outline, so no shade.
     */
    static void noFocusShade(View v) {
        v.setDefaultFocusHighlightEnabled(false);
    }

    /**
     * Make a tappable view reachable with a D-pad or controller (Retroid Pocket, AYN Odin) and draw
     * an outline (colour 0 = the usual one) while it has the focus. Touch is unchanged. Call it
     * after setBackground: the outline is drawn over the background, not as a foreground, because a
     * single-line TextView with centred text is scrolled sideways and a foreground scrolls with it.
     */
    void focusRing(View v, float radius, int color) {
        v.setFocusable(true);
        GradientDrawable r = ring(radius);
        if (color != 0) {
            r.setStroke(dp(3), color);
        }
        Drawable base = v.getBackground();
        StateListDrawable bg = new StateListDrawable();
        if (base == null) {
            bg.addState(new int[] {android.R.attr.state_focused}, r);
            bg.addState(new int[0], new ColorDrawable(Color.TRANSPARENT));
        } else {
            Drawable.ConstantState cs = base.getConstantState();
            Drawable copy = cs == null ? base : cs.newDrawable().mutate();
            bg.addState(new int[] {android.R.attr.state_focused}, new android.graphics.drawable.LayerDrawable(new Drawable[] {copy, r}));
            bg.addState(new int[0], base);
        }
        v.setBackground(bg);
    }

    /** A white icon button at the top of the sidebar (landscape). */
    private android.widget.ImageView sideIcon(LinearLayout into, int icon, String label, View.OnClickListener click) {
        android.widget.ImageView v = new android.widget.ImageView(this);
        v.setImageResource(icon);
        v.setScaleType(android.widget.ImageView.ScaleType.CENTER);
        v.setContentDescription(label);
        StateListDrawable bg = new StateListDrawable();
        bg.addState(new int[] {android.R.attr.state_pressed}, round(0x33ffffff, 0, 20));
        bg.addState(new int[0], new ColorDrawable(Color.TRANSPARENT));
        v.setBackground(bg);
        focusRing(v, 20, look.barFg);
        v.setOnClickListener(click);
        into.addView(v, new LinearLayout.LayoutParams(dp(40), dp(40)));
        return v;
    }

    /** The app bar's overflow menu, from the sidebar's menu button (or Start on a controller). */
    private void showSideMenu(View anchor) {
        android.widget.PopupMenu pm = new android.widget.PopupMenu(this, anchor);
        addMenuItems(pm.getMenu());
        pm.setOnMenuItemClickListener(this::onOptionsItemSelected);
        pm.show();
    }

    /** Landscape with room for a sidebar: the side layout (see {@link #side}). */
    private static boolean sideLayout(Configuration c) {
        return c.orientation == Configuration.ORIENTATION_LANDSCAPE && c.screenWidthDp >= 480;
    }

    /** The screen turned (the activity is not recreated: configChanges): switch layouts, keep the state. */
    @Override
    public void onConfigurationChanged(Configuration c) {
        super.onConfigurationChanged(c);
        if (welcome != null && welcome.isShowing()) {
            // the Welcome page is laid out for the screen's width: lay it out again
            welcome.dismiss();
            ui.post(this::showWelcome);
        }
        if (sideLayout(c) == side || search == null) {
            return;
        }
        if (dragKey != null) {
            endDrag();
        }
        String query = search.getText().toString();
        int first = listView.getFirstVisiblePosition();
        View top = listView.getChildAt(0);
        int offset = top == null ? 0 : top.getTop();
        CharSequence statusText = status.getText();
        int shown = progress.getVisibility();
        boolean indeterminate = progress.isIndeterminate();
        int max = progress.getMax(), done = progress.getProgress();
        boolean hadFocus = !listView.isInTouchMode();
        JSONObject open = sheet != null && sheet.isShowing() ? sheetRow : null;
        if (open != null) {
            sheet.dismiss();
        }
        buildLayout();
        search.setText(query);
        ui.removeCallbacks(refreshSoon);
        refresh();
        progress.setVisibility(shown);
        progress.setIndeterminate(indeterminate);
        progress.setMax(max);
        progress.setProgress(done);
        if (busy) {
            status.setText(statusText);
        }
        listView.setSelectionFromTop(first, offset);
        if (hadFocus) {
            listView.requestFocus(); // a controller user goes on in the list, not in the search box
        }
        if (open != null) {
            showSheet(open);
        }
    }

    private void buildLayout() {
        side = sideLayout(getResources().getConfiguration());
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(side ? LinearLayout.HORIZONTAL : LinearLayout.VERTICAL);
        root.setBackgroundColor(look.page);
        // the search bar, status line (portrait), progress and list go here: root, or the right column
        LinearLayout main = root;
        LinearLayout sideBar = null;

        tabBox = new LinearLayout(this);
        if (side) {
            // landscape: a navy sidebar like the Windows app's: New releases, the tabs, "+", and at
            // the bottom the status line; the list keeps the whole height on the right
            sideBar = new LinearLayout(this);
            sideBar.setOrientation(LinearLayout.VERTICAL);
            sideBar.setBackgroundColor(look.bar);
            // the app bar's place: the rooster, then Add, Check for updates and the menu
            LinearLayout head = new LinearLayout(this);
            head.setOrientation(LinearLayout.HORIZONTAL);
            head.setGravity(Gravity.CENTER_VERTICAL);
            head.setPadding(dp(14), dp(8), dp(6), dp(2));
            android.widget.ImageView logo = new android.widget.ImageView(this);
            logo.setImageResource(R.drawable.logo);
            logo.setContentDescription("RepoRoost");
            head.addView(logo, new LinearLayout.LayoutParams(dp(30), dp(30)));
            head.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1f));
            sideAdd = sideIcon(head, R.drawable.ic_add, "Add project", v -> showAddDialog(""));
            sideCheck = sideIcon(head, R.drawable.ic_refresh, "Check for updates", v -> checkOrStop());
            sideMore = sideIcon(head, R.drawable.ic_more, "More options", this::showSideMenu);
            sideBar.addView(head);
            ScrollView sc = new ScrollView(this);
            noFocusShade(sc);
            sc.setVerticalScrollBarEnabled(false);
            tabBox.setOrientation(LinearLayout.VERTICAL);
            tabBox.setPadding(dp(10), dp(6), dp(10), dp(4));
            sc.addView(tabBox);
            tabScroll = sc;
            sideBar.addView(sc, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
            int width = Math.min(220, Math.max(160, getResources().getConfiguration().screenWidthDp * 3 / 10));
            root.addView(sideBar, new LinearLayout.LayoutParams(dp(width), ViewGroup.LayoutParams.MATCH_PARENT));
            main = new LinearLayout(this);
            main.setOrientation(LinearLayout.VERTICAL);
            root.addView(main, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f));
        } else {
            // tabs on the navy band under the app bar: "New releases", then the tabs (tap = show,
            // long-press = menu, swipe the list = next/previous)
            HorizontalScrollView hs = new HorizontalScrollView(this);
            noFocusShade(hs);
            hs.setHorizontalScrollBarEnabled(false);
            hs.setBackgroundColor(look.bar);
            tabBox.setOrientation(LinearLayout.HORIZONTAL);
            tabBox.setPadding(dp(12), dp(2), dp(12), dp(12));
            hs.addView(tabBox);
            tabScroll = hs;
            root.addView(hs);
            sideAdd = sideCheck = sideMore = null;
        }
        if (getActionBar() != null) {
            if (side) {
                getActionBar().hide(); // its height goes to the list
            } else {
                getActionBar().show();
            }
        }

        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(dp(12), dp(side ? 8 : 12), dp(12), dp(side ? 8 : 4));
        search = new EditText(this);
        search.setHint("Search (tag:name, no:tags)");
        search.setSingleLine(true);
        search.setTextSize(14);
        search.setTextColor(look.fg);
        search.setHintTextColor(look.muted);
        search.setImeOptions(EditorInfo.IME_ACTION_SEARCH);
        search.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        search.setBackground(round(look.field, look.border, 21));
        search.setPadding(dp(16), 0, dp(12), 0);
        search.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int a, int b, int c) {}
            @Override public void onTextChanged(CharSequence s, int a, int b, int c) {}
            @Override public void afterTextChanged(Editable s) {
                ui.removeCallbacks(refreshSoon);
                ui.postDelayed(refreshSoon, 200);
            }
        });
        bar.addView(search, new LinearLayout.LayoutParams(0, dp(42), 1f));
        filterSpin = new Spinner(this);
        filterSpin.setBackground(round(look.field, look.border, 21));
        filterSpin.setPadding(dp(12), 0, dp(8), 0);
        filterSpin.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener() {
            @Override public void onItemSelected(AdapterView<?> parent, View view, int pos, long id) {
                if (!fillingFilter && pos < filterValues.size() && !filterValues.get(pos).equals(filter)) {
                    filter = filterValues.get(pos);
                    refresh();
                }
            }
            @Override public void onNothingSelected(AdapterView<?> parent) {}
        });
        LinearLayout.LayoutParams fp = new LinearLayout.LayoutParams(dp(140), dp(42));
        fp.setMarginStart(dp(8));
        bar.addView(filterSpin, fp);
        main.addView(bar);

        status = new TextView(this);
        if (sideBar != null) {
            View line = new View(this);
            line.setBackgroundColor(0x1affffff);
            sideBar.addView(line, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 1));
            status.setPadding(dp(14), dp(8), dp(14), dp(12));
            status.setTextSize(12);
            status.setTextColor(look.barMuted);
            // a long message (the rate limit, an import) must not squeeze the tabs: six lines, and
            // the whole text on a tap (or A)
            status.setMaxLines(6);
            status.setEllipsize(TextUtils.TruncateAt.END);
            focusRing(status, 8, look.barFg);
            status.setOnClickListener(v -> {
                if (status.getLayout() != null && status.getLayout().getEllipsisCount(status.getLineCount() - 1) > 0) {
                    alert("Status", status.getText().toString());
                }
            });
            sideBar.addView(status);
        } else {
            status.setPadding(dp(16), dp(4), dp(16), dp(8));
            status.setTextSize(13);
            status.setTextColor(subColor());
            main.addView(status);
        }

        progress = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        progress.setVisibility(View.GONE);
        main.addView(progress, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(6)));

        ListView list = new ListView(this);
        listView = list;
        list.setBackgroundColor(look.card);
        list.setDivider(new android.graphics.drawable.ColorDrawable(look.line));
        list.setDividerHeight(1);
        list.setAdapter(adapter);
        list.setDrawSelectorOnTop(true);
        // with a D-pad or controller: a ring round the selected row (touch: a light press shade)
        StateListDrawable selector = new StateListDrawable();
        selector.addState(new int[] {android.R.attr.state_pressed}, new ColorDrawable(dark ? 0x22ffffff : 0x14000000));
        selector.addState(new int[] {android.R.attr.state_focused}, ring(0));
        selector.addState(new int[0], new ColorDrawable(Color.TRANSPARENT));
        list.setSelector(selector);
        list.setOnItemClickListener((parent, view, pos, id) -> showSheet(adapter.rows.get(pos)));
        // tap and hold: drag the project to a new place in the list, or onto a tab; drag and drop
        // needs a finger, so a long press of A (D-pad centre) opens a menu with Move up / down instead
        list.setOnItemLongClickListener((parent, view, pos, id) -> {
            if (list.isInTouchMode()) {
                startRowDrag(view, adapter.rows.get(pos));
            } else {
                showRowMenu(pos);
            }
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
                startCheck(null, allNew || allTabs);
            }
        });
        main.addView(pull, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        setContentView(root);
    }

    // -------------------------------------------------------------------------
    // The list
    // -------------------------------------------------------------------------
    private JSONObject viewArgs() {
        return Core.args("query", search.getText().toString(), "filter", filter, "allNew", allNew, "allTabs", allTabs);
    }

    void refresh() {
        if (!Remote.on()) {
            applyView(Core.run("view", viewArgs()));
            return;
        }
        if (viewRunning) {
            viewPending = true; // once more when the current answer is in
            return;
        }
        viewRunning = true;
        JSONObject args = viewArgs();
        net.execute(() -> {
            JSONObject v = Core.run("view", args);
            ui.post(() -> {
                viewRunning = false;
                if (isDestroyed()) {
                    return;
                }
                if (v.optBoolean("ok")) {
                    applyView(v);
                } else {
                    serverProblem(v);
                }
                if (viewPending) {
                    viewPending = false;
                    refresh();
                }
            });
        });
    }

    /** Server mode: the server could not be reached, or the session ended. The last list stays. */
    private void serverProblem(JSONObject v) {
        if (v.optBoolean("signedOut")) {
            new AlertDialog.Builder(this)
                    .setTitle("RepoRoost server")
                    .setMessage(v.optString("message"))
                    .setPositiveButton("Connect", (d, w) -> Dialogs.showServer(this))
                    .setNegativeButton("Later", null)
                    .show();
        }
        if (!busy) {
            status.setText(v.optString("message"));
        }
        if (adapter.getCount() == 0) {
            empty.setText(v.optString("message") + "\n\nSettings > Server shows the address, or disconnects to use the list on this phone.");
            empty.setVisibility(View.VISIBLE);
        }
    }

    private void applyView(JSONObject v) {
        if (Remote.on()) {
            lastView = v;
            updateColor = v.optInt("updateColor", updateColor);
        }
        allUpdates = v.optInt("allUpdates");
        hasToken = v.optBoolean("hasToken");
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
        if (total == 0 && v.optInt("allTotal") > 0 && !allTabs) {
            empty.setText(currentTab.isEmpty()
                    ? "Nothing left in Main: every project is in one of your tabs.\n\nTap + to add one, or open a project and choose Move to tab \u2192 Main."
                    : "No projects in " + currentTab + " yet.\n\nOpen a project and choose Move to tab, or add one while this tab is shown.");
            empty.setVisibility(View.VISIBLE);
        } else if (total == 0) {
            empty.setText("No projects yet.\n\nTap + to add one: paste a GitHub, GitLab, Codeberg, Gitea or Forgejo link "
                    + "(or share a link to RepoRoost from your browser).\n\nHave a RepoRoost server? Settings \u2192 Server connects to it; or Export there, "
                    + "then menu → Import here.");
            empty.setVisibility(View.VISIBLE);
        } else if (list.isEmpty() && allNew) {
            empty.setText("No new releases. Everything you follow is up to date.");
            empty.setVisibility(View.VISIBLE);
        } else if (list.isEmpty()) {
            empty.setText("Nothing matches the search or filter.");
            empty.setVisibility(View.VISIBLE);
        } else {
            empty.setVisibility(View.GONE);
        }
        if (!busy) {
            String summary = (tabs.length() <= 1 ? "" : (currentTab.isEmpty() ? "Main" : currentTab) + ": ") + total + (total == 1 ? " project" : " projects");
            if (allNew) {
                summary = "New releases: " + list.size() + (list.size() == 1 ? " project" : " projects") + " with an update, in every tab";
            } else if (allTabs) {
                summary = "All projects: " + (list.size() == total ? "" : list.size() + " of ") + total + (total == 1 ? " project" : " projects");
            } else if (v.optBoolean("wide")) {
                summary = list.size() + " of " + v.optInt("allTotal") + " projects (all tabs)";
            } else if (list.size() != total) {
                summary = list.size() + " of " + summary;
            }
            int updates = v.optInt("updates");
            if (!allNew) {
                summary += " · " + updates + (updates == 1 ? " update" : " updates");
            }
            summary += " · " + v.optString("lastSync");
            int waiting = v.optInt("waiting");
            if (waiting > 0) {
                summary += " · " + waiting + " wait for the rate limit";
            }
            if (v.optBoolean("readOnly")) {
                summary += " · read-only";
            }
            // the sidebar (landscape) cuts long text: the short summary first there
            status.setText(message.isEmpty() ? summary : side ? summary + "\n" + message : message + "\n" + summary);
        }
    }

    // -------------------------------------------------------------------------
    // Tabs
    // -------------------------------------------------------------------------
    private void fillTabs(JSONArray list) {
        tabs = list;
        // a controller user keeps the focus on the same pill when the band is rebuilt
        View had = tabBox.findFocus();
        Object focusTag = had == null ? null : had.getTag();
        tabBox.removeAllViews();
        View selected = null;
        // "New releases": every project with an update, from every tab
        TextView news = tabPill("\u2193  New releases", allUpdates, allNew, 0);
        news.setTag("\u0000new");
        news.setOnClickListener(v -> {
            allNew = !allNew;
            allTabs = false;
            message = "";
            refresh();
        });
        tabBox.addView(news);
        // "All projects": every tab at once, as a filter (projects added here still go to Main)
        int allCount = 0;
        for (int i = 0; i < list.length(); i++) {
            allCount += list.optJSONObject(i).optInt("count");
        }
        TextView every = tabPill("\u25CE  All projects  " + allCount, 0, allTabs && !allNew, 0);
        every.setTag("\u0000all");
        every.setOnClickListener(v -> {
            allTabs = !allTabs || allNew;
            allNew = false;
            message = "";
            refresh();
        });
        tabBox.addView(every);
        for (int i = 0; i < list.length(); i++) {
            JSONObject t = list.optJSONObject(i);
            String name = t.optString("name");
            boolean on = !allNew && !allTabs && name.equalsIgnoreCase(currentTab);
            // the tab shown is marigold; the others sit on the navy band with their colour as a dot
            int dot = name.isEmpty() ? 0xffc9d6db : 0xff000000 | t.optInt("rgb", 0x4A5568);
            TextView pill = tabPill(t.optString("label"), t.optInt("updates"), on, dot);
            pill.setTag(name);
            pill.setOnClickListener(v -> {
                if (allNew || allTabs) {
                    allNew = false;
                    allTabs = false;
                    if (name.equalsIgnoreCase(currentTab)) {
                        refresh();
                        return;
                    }
                }
                selectTab(name);
            });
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
        if (allTabs && !allNew) {
            selected = every;
        } else if (allNew) {
            selected = news;
        }
        TextView plus = tabPill(list.length() <= 1 || side ? "+  New tab" : "+", 0, false, 0);
        plus.setTag("\u0000plus");
        plus.setOnClickListener(v -> newTab(null));
        acceptDrops(plus, null);
        tabBox.addView(plus);
        if (focusTag != null) {
            for (int i = 0; i < tabBox.getChildCount(); i++) {
                if (focusTag.equals(tabBox.getChildAt(i).getTag())) {
                    tabBox.getChildAt(i).requestFocus();
                }
            }
        }
        if (selected != null) {
            View sel = selected;
            tabScroll.post(() -> tabScroll.requestChildRectangleOnScreen(tabBox, new android.graphics.Rect(sel.getLeft(), sel.getTop(), sel.getRight(), sel.getBottom()), false));
        }
    }

    /** A pill on the tab band: marigold when on, else faint white; a colour dot; a count badge. */
    private TextView tabPill(String text, int count, boolean on, int dot) {
        TextView v = new TextView(this);
        android.text.SpannableStringBuilder sb = new android.text.SpannableStringBuilder();
        if (dot != 0) {
            sb.append("\u25A0  ");
            sb.setSpan(new android.text.style.ForegroundColorSpan(dot), 0, 1, 0);
        }
        sb.append(text);
        if (count > 0) {
            int start = sb.length();
            sb.append("  ").append(String.valueOf(count));
            sb.setSpan(new android.text.style.ForegroundColorSpan(on ? look.bar : look.accent), start, sb.length(), 0);
            sb.setSpan(new android.text.style.StyleSpan(Typeface.BOLD), start, sb.length(), 0);
        }
        v.setText(sb);
        v.setTextSize(14);
        v.setTextColor(on ? look.accentFg : look.barFg);
        v.setSingleLine(true);
        v.setTypeface(on ? Typeface.DEFAULT_BOLD : Typeface.DEFAULT);
        v.setGravity(Gravity.CENTER_VERTICAL);
        v.setPadding(dp(14), 0, dp(14), 0);
        v.setBackground(round(on ? look.accent : 0x1affffff, 0, 17));
        focusRing(v, 17, look.barFg); // white: it shows on the marigold pill and on the navy band
        LinearLayout.LayoutParams lp;
        if (side) {
            // the sidebar: full-width rows
            v.setEllipsize(TextUtils.TruncateAt.END);
            lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(40));
            lp.bottomMargin = dp(6);
        } else {
            lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(34));
            lp.setMarginEnd(dp(8));
        }
        v.setLayoutParams(lp);
        return v;
    }

    /** A colour swatch in the tab colour list. */
    private TextView swatch(String text, int fill) {
        TextView v = new TextView(this);
        v.setText(text);
        v.setTextSize(14);
        v.setTextColor(0xffffffff);
        v.setBackground(round(fill, 0, 16));
        focusRing(v, 16, 0);
        return v;
    }

    private void selectTab(String name) {
        if (name.equalsIgnoreCase(currentTab)) {
            return;
        }
        call("selectTab", Core.args("name", name), null);
        message = "";
        refresh(); // in server mode queued after selectTab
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

    /** L1 / R1 on a controller: the previous / next pill of the band, New releases and All included. */
    private void cyclePill(int step) {
        int n = tabs.length() + 2; // New releases, All projects, then the tabs
        int i = allNew ? 0 : 1;
        if (!allNew && !allTabs) {
            for (int k = 0; k < tabs.length(); k++) {
                if (tabs.optJSONObject(k).optString("name").equalsIgnoreCase(currentTab)) {
                    i = k + 2;
                }
            }
        }
        int next = ((i + step) % n + n) % n;
        message = "";
        if (next < 2) {
            allNew = next == 0;
            allTabs = next == 1;
            refresh();
            return;
        }
        String name = tabs.optJSONObject(next - 2).optString("name");
        allNew = false;
        allTabs = false;
        if (name.equalsIgnoreCase(currentTab)) {
            refresh();
        } else {
            selectTab(name);
        }
    }

    /**
     * Controller buttons (Retroid Pocket, AYN Odin and other handhelds). A, B and the D-pad already
     * work through Android (A = select, B = back, the stick moves like the D-pad); these add
     * L1 / R1 = previous / next tab, X = check for updates (or stop), Y = search, Start = menu.
     */
    @Override
    public boolean onKeyDown(int code, KeyEvent e) {
        if (dragKey == null) {
            switch (code) {
                case KeyEvent.KEYCODE_BUTTON_L1:
                case KeyEvent.KEYCODE_BUTTON_R1:
                    cyclePill(code == KeyEvent.KEYCODE_BUTTON_L1 ? -1 : 1);
                    return true;
                case KeyEvent.KEYCODE_BUTTON_X:
                    checkOrStop();
                    return true;
                case KeyEvent.KEYCODE_BUTTON_Y:
                    search.requestFocus();
                    return true;
                case KeyEvent.KEYCODE_BUTTON_START:
                    if (sideMore != null) {
                        showSideMenu(sideMore);
                    } else {
                        openOptionsMenu();
                    }
                    return true;
                default:
                    break;
            }
        }
        return super.onKeyDown(code, e);
    }

    /** A long press of A on a project (no drag and drop without a finger): move it or open it. */
    private void showRowMenu(int pos) {
        if (pos < 0 || pos >= adapter.rows.size()) {
            return;
        }
        JSONObject r = adapter.rows.get(pos);
        String key = r.optString("key");
        int n = adapter.rows.size();
        List<String> items = new ArrayList<>();
        List<Runnable> acts = new ArrayList<>();
        items.add("Details");
        acts.add(() -> showSheet(r));
        if (pos > 0) {
            items.add("Move up");
            acts.add(() -> moveRow(key, adapter.rows.get(pos - 1).optString("key"), false, pos - 1));
        }
        if (pos < n - 1) {
            items.add("Move down");
            acts.add(() -> moveRow(key, adapter.rows.get(pos + 1).optString("key"), true, pos + 1));
        }
        items.add("Move to tab\u2026");
        acts.add(() -> showMoveDialog(r));
        Intent obtainium = obtainiumIntent(r.optString("repoUrl"));
        if (obtainium != null) {
            items.add("Add to Obtainium");
            acts.add(() -> openObtainium(obtainium));
        }
        new AlertDialog.Builder(this)
                .setTitle(r.optString("title"))
                .setItems(items.toArray(new String[0]), (d, which) -> acts.get(which).run())
                .show();
    }

    /** Move a project before (or after) another one in the list, and keep it selected. */
    private void moveRow(String key, String target, boolean after, int newPos) {
        act("reorder", Core.args("key", key, "target", target, "after", after));
        listView.requestFocus();
        listView.setSelection(newPos);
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
                .setPositiveButton("Add", (d, w) -> call("addTab", Core.args("name", input.getText().toString()), r -> {
                    if (!r.optBoolean("ok")) {
                        show(r);
                        return;
                    }
                    String name = r.optString("name");
                    if (moveKey != null) {
                        act("moveToTab", Core.args("name", name, "keys", moveKey));
                    } else {
                        call("selectTab", Core.args("name", name), null);
                        message = "Tab " + name + " added. Open a project and choose Move to tab to fill it.";
                        refresh();
                    }
                }))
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
        String rule = "";
        for (int i = 0; i < tabs.length(); i++) {
            if (tabs.optJSONObject(i).optString("name").equalsIgnoreCase(name)) {
                rule = tabs.optJSONObject(i).optString("rule");
            }
        }
        final String ruleNow = rule;
        String[] items = {"Check this tab", "Rename\u2026", "Color\u2026", rule.isEmpty() ? "Tab rule\u2026" : "Tab rule: " + rule + "\u2026",
                "Move left", "Move right", "Delete tab\u2026"};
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
                                    .setPositiveButton("Rename", (d2, w) -> act("renameTab", Core.args("name", name, "new", input.getText().toString())))
                                    .setNegativeButton("Cancel", null)
                                    .show();
                            break;
                        }
                        case 2:
                            showTabColors(name);
                            break;
                        case 3:
                            Dialogs.showTabRule(this, name, ruleNow);
                            break;
                        case 4:
                        case 5:
                            call("shiftTab", Core.args("name", name, "delta", which == 4 ? -1 : 1), null);
                            refresh();
                            break;
                        default:
                            confirm("Delete the tab " + name + "?", "Its projects go back to Main; only the tab goes.", "Delete",
                                    () -> act("deleteTab", Core.args("name", name)));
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
            TextView v = swatch(names.optString(i), c);
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            lp.setMargins(0, dp(4), 0, dp(4));
            v.setLayoutParams(lp);
            v.setPadding(dp(16), dp(10), dp(16), dp(10));
            int slot = i;
            v.setOnClickListener(x -> {
                dlg.dismiss();
                call("tabColor", Core.args("name", name, "color", slot), null);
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
                        act("moveToTab", Core.args("name", names.get(which), "keys", key));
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
        if (!row.startDragAndDrop(clip, new DragViews.NameShadow(row, r.optString("title"), dark), dragKey, 0)) {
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
            line = new DragViews.DropLine(false, dark, dp(4));
        } else if (dragKey != null && pos == n - 1 && dropIndex == n) {
            line = new DragViews.DropLine(true, dark, dp(4));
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
        endDrag();
        act("reorder", Core.args("key", key, "target", target, "after", after));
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
                        act("moveToTab", Core.args("name", name, "keys", key));
                    }
                    return true;
                }
                default:
                    return true;
            }
        });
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
            View avatar;
            TextView name, date, sub;
            LinearLayout release, tags;
        }

        @Override
        public View getView(int pos, View view, ViewGroup parent) {
            Holder h;
            if (view == null) {
                // [avatar] name ............ date
                //          old -> [new]  (or: tag · up to date)
                //          owner/repo · in Games
                //          [tag] [tag]
                LinearLayout row = new LinearLayout(MainActivity.this);
                row.setOrientation(LinearLayout.HORIZONTAL);
                row.setPadding(dp(16), dp(side ? 9 : 12), dp(14), dp(side ? 9 : 12));
                h = new Holder();
                h.avatar = new View(MainActivity.this);
                LinearLayout.LayoutParams ap = new LinearLayout.LayoutParams(dp(40), dp(40));
                ap.setMarginEnd(dp(12));
                row.addView(h.avatar, ap);
                LinearLayout col = new LinearLayout(MainActivity.this);
                col.setOrientation(LinearLayout.VERTICAL);
                LinearLayout top = new LinearLayout(MainActivity.this);
                top.setOrientation(LinearLayout.HORIZONTAL);
                top.setGravity(Gravity.CENTER_VERTICAL);
                h.name = new TextView(MainActivity.this);
                h.name.setTextSize(16);
                h.name.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
                h.name.setSingleLine(true);
                h.name.setEllipsize(TextUtils.TruncateAt.END);
                top.addView(h.name, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
                h.date = new TextView(MainActivity.this);
                h.date.setTextSize(12);
                h.date.setSingleLine(true);
                h.date.setPadding(dp(8), 0, 0, 0);
                top.addView(h.date);
                col.addView(top);
                h.release = new LinearLayout(MainActivity.this);
                h.release.setOrientation(LinearLayout.HORIZONTAL);
                h.release.setGravity(Gravity.CENTER_VERTICAL);
                h.release.setPadding(0, dp(3), 0, dp(2));
                col.addView(h.release);
                h.sub = new TextView(MainActivity.this);
                h.sub.setTextSize(12);
                h.sub.setSingleLine(true);
                h.sub.setEllipsize(TextUtils.TruncateAt.END);
                h.tags = new LinearLayout(MainActivity.this);
                h.tags.setOrientation(LinearLayout.HORIZONTAL);
                if (side) {
                    // landscape: the tags at the end of the owner/repo line (one line less per row)
                    LinearLayout subLine = new LinearLayout(MainActivity.this);
                    subLine.setOrientation(LinearLayout.HORIZONTAL);
                    subLine.setGravity(Gravity.CENTER_VERTICAL);
                    subLine.addView(h.sub, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
                    h.tags.setPadding(dp(8), 0, 0, 0);
                    subLine.addView(h.tags);
                    col.addView(subLine);
                } else {
                    col.addView(h.sub);
                    h.tags.setPadding(0, dp(5), 0, 0);
                    col.addView(h.tags);
                }
                row.addView(col, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
                row.setTag(h);
                view = row;
            } else {
                h = (Holder) view.getTag();
            }
            JSONObject r = rows.get(pos);
            boolean update = r.optBoolean("update");
            int fg = look.fg;
            int bg = look.card;
            if (update) {
                int i = Math.max(0, Math.min(updateColor, UPDATE_DARK.length - 1));
                int[] c = (dark ? UPDATE_DARK : UPDATE_LIGHT)[i];
                bg = i == 0 && "black".equals(themeName) ? look.blackSky() : 0xff000000 | c[0];
                fg = 0xff000000 | c[1];
            }
            // rows with an update: the highlight, and a marigold stripe on the left edge
            view.setBackground(new Look.RowBackground(bg, update ? look.accent : 0, dp(4)));
            applyDragLook(view, pos, r.optString("key"));
            h.avatar.setBackground(new Look.Avatar(r.optString("title"), dp(14)));
            h.name.setText(r.optString("name"));
            h.name.setTextColor(fg);
            String pub = r.optString("published");
            h.date.setText(pub.equals("-") ? "" : shortDate(pub));
            h.date.setTextColor(look.muted);
            fillRelease(h.release, r, fg, false);
            String sub = r.optString("repo");
            if (r.optBoolean("otherTab") || allNew || allTabs) {
                sub += " \u00b7 in " + r.optString("tabName");
            }
            h.sub.setText(sub);
            h.sub.setTextColor(look.muted);
            fillTags(h.tags, r.optJSONArray("tags"));
            return view;
        }
    }

    /** "2026-11-22" -> "Nov 22" (this year) or "Nov 22, 2025". */
    private static String shortDate(String iso) {
        String[] months = {"Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"};
        try {
            int y = Integer.parseInt(iso.substring(0, 4)), m = Integer.parseInt(iso.substring(5, 7)), d = Integer.parseInt(iso.substring(8, 10));
            String s = months[m - 1] + " " + d;
            int now = java.util.Calendar.getInstance().get(java.util.Calendar.YEAR);
            return y == now ? s : s + ", " + y;
        } catch (Exception e) {
            return iso;
        }
    }

    /** The release line: old -> [new] for an update, "tag · up to date", or the status (errors, none). */
    private void fillRelease(LinearLayout box, JSONObject r, int fg, boolean big) {
        box.removeAllViews();
        float size = big ? 14 : 13;
        String kind = r.optString("kind");
        if (r.optBoolean("update")) {
            String old = r.optString("seenTag");
            if (!old.isEmpty()) {
                box.addView(text(old, size, look.muted, false));
                box.addView(text("  \u2192  ", size, look.badge, false));
            }
            TextView badge = text(r.optString("latestTag"), size, 0xffffffff, true);
            badge.setPadding(dp(8), dp(1), dp(8), dp(1));
            badge.setBackground(round(look.badge, 0, 6));
            box.addView(badge);
        } else if (kind.equals("error") || kind.equals("none")) {
            TextView t = text(r.optString("status"), size, kind.equals("error") ? look.error : look.muted, false);
            t.setMaxLines(2);
            t.setEllipsize(TextUtils.TruncateAt.END);
            box.addView(t);
        } else {
            box.addView(text(r.optString("latestTag"), size, fg, false));
            box.addView(text("  \u00b7 up to date", size, look.muted, false));
        }
    }

    private TextView text(String s, float size, int color, boolean bold) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextSize(size);
        t.setTextColor(color);
        t.setSingleLine(true);
        if (bold) {
            t.setTypeface(Typeface.DEFAULT_BOLD);
        }
        return t;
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
            box.addView(pill("+" + (n - shown), look.line, look.fg));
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
        addMenuItems(m);
        updateMenu();
        return true;
    }

    /** The menu's items past Add and Check (the app bar's overflow, or the sidebar's menu). */
    private void addMenuItems(Menu m) {
        m.add(0, M_SEEN_ALL, 2, "Mark all as seen");
        m.add(0, M_SORT, 3, "Sort by…");
        m.add(0, M_ALLTABS, 3, "Search all tabs").setCheckable(true).setChecked(searchAllTabsOn());
        m.add(0, M_IMPORT, 4, "Import…");
        m.add(0, M_EXPORT, 5, "Export…");
        m.add(0, M_SETTINGS, 6, "Settings");
        m.add(0, M_ABOUT, 7, "About");
    }

    private void updateMenu() {
        boolean stop = busy && cancel != null;
        if (sideCheck != null) {
            sideCheck.setImageResource(stop ? R.drawable.ic_stop : R.drawable.ic_refresh);
            sideCheck.setContentDescription(stop ? "Stop" : "Check for updates");
            sideAdd.setEnabled(!busy);
            sideAdd.setAlpha(busy ? 0.4f : 1f);
        }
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
                checkOrStop();
                return true;
            case M_SEEN_ALL:
                confirm("Mark all as seen?", "Every update in the list counts as seen.", "Mark as seen",
                        () -> act("markSeen", Core.args("keys", "")));
                return true;
            case M_SORT:
                Dialogs.showSort(this);
                return true;
            case M_ALLTABS: {
                boolean on = !item.isChecked();
                item.setChecked(on);
                call("setSettings", Core.args("searchAllTabs", on), null);
                message = on ? "Search all tabs: a search or filter now looks in every tab." : "A search or filter looks in the tab shown.";
                refresh();
                return true;
            }
            case M_IMPORT:
                startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"), REQ_IMPORT);
                return true;
            case M_EXPORT:
                if (adapter.getCount() == 0 && (Remote.on() ? lastView.optInt("allTotal")
                        : Core.run("view", Core.args("query", "", "filter", "all")).optInt("allTotal")) == 0) {
                    toast("There are no projects to export yet.");
                    return true;
                }
                startActivityForResult(new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/json")
                        .putExtra(Intent.EXTRA_TITLE, "reporoost-export-" + Core.now().substring(0, 10) + ".json"), REQ_EXPORT);
                return true;
            case M_SETTINGS:
                Dialogs.showSettings(this);
                return true;
            case M_ABOUT:
                Dialogs.showAbout(this);
                return true;
            default:
                return super.onOptionsItemSelected(item);
        }
    }

    // -------------------------------------------------------------------------
    // Actions
    // -------------------------------------------------------------------------
    /** The Check for updates button (and X on a controller): check the tab shown, or stop the check. */
    private void checkOrStop() {
        if (busy && cancel != null) {
            cancel.set(true);
            status.setText("Stopping…");
        } else if (!busy) {
            startCheck(null, allNew || allTabs);
        }
    }

    private void setBusy(boolean b, String text) {
        busy = b;
        progress.setVisibility(b ? View.VISIBLE : View.GONE);
        if (text != null) {
            status.setText(text);
        }
        updateMenu();
    }

    /** Show an operation's message (if any) and refresh the list. */
    void show(JSONObject r) {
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
        if (Remote.on()) {
            if (busy) {
                toast("A check is already running.");
                pull.setRefreshing(false);
                return;
            }
            startServerCheck(keys == null && (everything || (currentTab.isEmpty() && tabs.length() <= 1)), keys);
            return;
        }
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

    /**
     * Server mode: ask the server to check (these projects, every project, or the tab shown) and
     * follow its progress once a second until it is done. Stop asks the server to stop.
     */
    private void startServerCheck(boolean all, List<String> keys) {
        AtomicBoolean stop = new AtomicBoolean();
        cancel = stop;
        message = "";
        progress.setIndeterminate(true);
        setBusy(true, "Asking the server to check\u2026");
        JSONObject args = keys != null ? Core.args("keys", String.join("\n", keys))
                : all ? Core.args("all", true) : Core.args("tab", currentTab);
        JSONObject poll = viewArgs();
        new Thread(() -> {
            JSONObject r = Core.run("check", args);
            String why = r.optString("message");
            if (!r.optBoolean("ok") && !why.startsWith("A check is already running")) {
                ui.post(() -> finishServerCheck(r));
                return;
            }
            boolean stopSent = false;
            while (true) {
                try {
                    Thread.sleep(1000);
                } catch (InterruptedException e) {
                    break;
                }
                if (stop.get() && !stopSent) {
                    Core.run("stop", null);
                    stopSent = true;
                }
                JSONObject v = Core.run("view", poll);
                JSONObject c = v.optJSONObject("check");
                if (!v.optBoolean("ok") || c == null || !c.optBoolean("running")) {
                    ui.post(() -> finishServerCheck(v));
                    return;
                }
                ui.post(() -> {
                    if (!isDestroyed() && busy) {
                        progress.setIndeterminate(false);
                        progress.setMax(Math.max(c.optInt("total"), 1));
                        progress.setProgress(c.optInt("done"));
                        status.setText(stop.get() ? "Stopping\u2026" : c.optString("text"));
                    }
                });
            }
        }, "RepoRoost server check").start();
    }

    private void finishServerCheck(JSONObject v) {
        if (isDestroyed()) {
            return;
        }
        cancel = null;
        pull.setRefreshing(false);
        setBusy(false, null);
        if (v.optBoolean("ok")) {
            message = v.optString("status");
            refresh();
        } else {
            show(v);
        }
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
        // from All projects or New releases a new project goes to Main (its tab rule may move it on)
        final boolean toMain = allTabs || allNew;
        progress.setIndeterminate(true);
        setBusy(true, "Adding " + text.trim() + "…");
        bg.execute(() -> {
            JSONObject r = Core.run("add", Core.args("text", text, "now", Core.now(), "toMain", toMain));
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

    /**
     * Tap a project: a sheet from the bottom with everything about it (the Windows app's details
     * panel): name, description, the new release, Mark as seen / Release / Repo, the release notes,
     * tags, and the rest of the actions. Swipe it down or tap outside to close it.
     *
     * In landscape it comes in from the right edge at full height and scrolls as a whole, with the
     * actions above the release notes (so a controller reaches them without going through the notes).
     */
    private void showSheet(JSONObject r) {
        final String key = r.optString("key");
        final boolean update = r.optBoolean("update");
        final boolean hasRelease = !r.optString("release").equals("-");
        // with a D-pad or controller, selectable text would take the focus and the arrow keys
        final boolean touch = listView.isInTouchMode();
        android.app.Dialog d = new android.app.Dialog(this);
        sheet = d;
        sheetRow = r;
        d.setOnDismissListener(x -> {
            if (sheet == d) {
                sheet = null;
            }
        });
        d.requestWindowFeature(android.view.Window.FEATURE_NO_TITLE);
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        GradientDrawable bgd = new GradientDrawable();
        bgd.setColor(look.sheet);
        float rad = dp(22);
        bgd.setCornerRadii(side ? new float[] {rad, rad, 0, 0, 0, 0, rad, rad} : new float[] {rad, rad, rad, rad, 0, 0, 0, 0});
        if (!side) {
            box.setBackground(bgd);
        }
        int pad = dp(20);

        // the handle, then avatar + name + where
        View handle = new View(this);
        handle.setBackground(round(look.border, 0, 2));
        LinearLayout.LayoutParams hp = new LinearLayout.LayoutParams(dp(40), dp(4));
        hp.gravity = Gravity.CENTER_HORIZONTAL;
        hp.setMargins(0, dp(10), 0, dp(8));
        if (side) {
            box.setPadding(0, dp(14), 0, 0);
        } else {
            box.addView(handle, hp);
        }
        LinearLayout head = new LinearLayout(this);
        head.setOrientation(LinearLayout.HORIZONTAL);
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.setPadding(pad, dp(4), pad, 0);
        View av = new View(this);
        av.setBackground(new Look.Avatar(r.optString("title"), dp(16)));
        LinearLayout.LayoutParams avp = new LinearLayout.LayoutParams(dp(48), dp(48));
        avp.setMarginEnd(dp(12));
        head.addView(av, avp);
        LinearLayout names = new LinearLayout(this);
        names.setOrientation(LinearLayout.VERTICAL);
        TextView title = text(r.optString("name"), 20, look.fg, true);
        title.setEllipsize(TextUtils.TruncateAt.END);
        names.addView(title);
        TextView where = text(r.optString("repo") + " \u00b7 " + r.optString("source") + " \u00b7 in " + r.optString("tabName"), 13, look.muted, false);
        where.setEllipsize(TextUtils.TruncateAt.END);
        names.addView(where);
        head.addView(names, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        box.addView(head);
        String desc = r.optString("description");
        if (r.optString("kind").equals("error")) {
            desc = r.optString("status");
        }
        if (!desc.isEmpty()) {
            TextView dv = new TextView(this);
            dv.setText(desc);
            dv.setTextSize(14);
            dv.setTextColor(r.optString("kind").equals("error") ? look.error : look.fg);
            dv.setLineSpacing(0, 1.15f);
            dv.setMaxLines(4);
            dv.setEllipsize(TextUtils.TruncateAt.END);
            dv.setTextIsSelectable(touch);
            dv.setPadding(pad, dp(10), pad, 0);
            box.addView(dv);
        }
        box.addView(divider(dp(14)));

        // the release, and the three main actions
        LinearLayout rel = new LinearLayout(this);
        rel.setOrientation(LinearLayout.HORIZONTAL);
        rel.setGravity(Gravity.CENTER_VERTICAL);
        rel.setPadding(pad, 0, pad, 0);
        if (update) {
            rel.addView(text("New release  ", 14, look.fg, true));
        }
        LinearLayout relLine = new LinearLayout(this);
        relLine.setOrientation(LinearLayout.HORIZONTAL);
        relLine.setGravity(Gravity.CENTER_VERTICAL);
        fillRelease(relLine, r, look.fg, true);
        rel.addView(relLine, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        String pub = r.optString("published");
        if (!pub.equals("-")) {
            rel.addView(text(shortDate(pub), 13, look.muted, false));
        }
        box.addView(rel);
        LinearLayout acts = new LinearLayout(this);
        acts.setOrientation(LinearLayout.HORIZONTAL);
        acts.setPadding(pad, dp(12), pad, 0);
        TextView main = update ? sheetButton("\u2713  Mark as seen", true) : sheetButton("\u21bb  Check now", true);
        main.setOnClickListener(v -> {
            d.dismiss();
            if (update) {
                act("markSeen", Core.args("keys", key));
            } else {
                startCheck(Collections.singletonList(key), false);
            }
        });
        acts.addView(main, new LinearLayout.LayoutParams(0, dp(44), 1.6f));
        TextView relBtn = sheetButton("Release", false);
        relBtn.setEnabled(hasRelease);
        relBtn.setAlpha(hasRelease ? 1f : 0.4f);
        relBtn.setOnClickListener(v -> openUrl(r.optString("releaseUrl")));
        LinearLayout.LayoutParams bp = new LinearLayout.LayoutParams(0, dp(44), 1f);
        bp.setMarginStart(dp(8));
        acts.addView(relBtn, bp);
        TextView repoBtn = sheetButton("Repo", false);
        repoBtn.setOnClickListener(v -> openUrl(r.optString("repoUrl")));
        acts.addView(repoBtn, new LinearLayout.LayoutParams(bp));
        box.addView(acts);
        // Obtainium (installs and updates Android apps from their releases) gets the repository when
        // it is on the phone: a full-width button of its own, right under the main actions
        Intent obtainium = obtainiumIntent(r.optString("repoUrl"));
        if (obtainium != null) {
            TextView ob = sheetButton("\u2B07  Add to Obtainium", false);
            ob.setTextColor(look.accentFg);
            ob.setBackground(round(look.accent, 0, 12));
            ob.setTypeface(Typeface.DEFAULT_BOLD);
            focusRing(ob, 12, look.barFg);
            ob.setOnClickListener(v -> {
                d.dismiss();
                openObtainium(obtainium);
            });
            LinearLayout.LayoutParams op = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(44));
            op.setMargins(pad, dp(8), pad, 0);
            box.addView(ob, op);
        }
        box.addView(divider(dp(14)));

        // the release notes: read now with a token, else on request
        LinearLayout notesBox = new LinearLayout(this);
        notesBox.setOrientation(LinearLayout.VERTICAL);
        TextView notesLabel = text("RELEASE NOTES", 11, look.muted, true);
        notesLabel.setLetterSpacing(0.06f);
        notesLabel.setPadding(pad, 0, pad, dp(6));
        notesBox.addView(notesLabel);
        TextView notes = new TextView(this);
        notes.setTextSize(14);
        notes.setTextColor(look.fg);
        notes.setLineSpacing(0, 1.15f);
        notes.setTextIsSelectable(touch);
        notes.setPadding(pad, 0, pad, dp(side ? 20 : 8));
        View notesView = notes;
        if (side) {
            notesBox.addView(notes); // the whole sheet scrolls
        } else {
            ScrollView notesScroll = new ScrollView(this);
            noFocusShade(notesScroll);
            notesScroll.addView(notes);
            int screenH = getResources().getDisplayMetrics().heightPixels;
            notesBox.addView(notesScroll, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Math.max(dp(140), screenH / 3)));
            notesView = notesScroll;
        }
        if (!hasRelease) {
            notes.setText("No releases yet.");
            notes.setTextColor(look.muted);
        } else if (hasToken) {
            loadNotesInto(key, notes);
        } else {
            // without a token, notes cost one of the 60 API calls an hour: read them on request
            TextView load = sheetButton("Load release notes", false);
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(40));
            lp.setMargins(pad, 0, pad, dp(8));
            load.setPadding(dp(16), 0, dp(16), 0);
            notesBox.addView(load, notesBox.indexOfChild(notesView), lp);
            notes.setVisibility(View.GONE);
            load.setOnClickListener(v -> {
                notesBox.removeView(load);
                notes.setVisibility(View.VISIBLE);
                loadNotesInto(key, notes);
                if (!touch) {
                    main.requestFocus(); // the focused button is gone
                }
            });
        }
        if (!side) {
            box.addView(notesBox);
            box.addView(divider(0));
        }

        // tags, then the rest of the actions
        LinearLayout tagRow = new LinearLayout(this);
        tagRow.setOrientation(LinearLayout.HORIZONTAL);
        tagRow.setPadding(pad, side ? 0 : dp(10), pad, 0);
        fillTags(tagRow, r.optJSONArray("tags"));
        if (tagRow.getChildCount() > 0) {
            box.addView(tagRow);
        }
        HorizontalScrollView more = new HorizontalScrollView(this);
        noFocusShade(more);
        more.setHorizontalScrollBarEnabled(false);
        LinearLayout moreBox = new LinearLayout(this);
        moreBox.setOrientation(LinearLayout.HORIZONTAL);
        moreBox.setPadding(pad, dp(10), pad, dp(16));
        String[] labels = {"Tags", "Move to tab", "Rename", r.optBoolean("favorite") ? "\u2605 Favorite" : "\u2606 Favorite", "Check now", "Remove"};
        Runnable[] actions = {
            () -> showTagsDialog(r),
            () -> showMoveDialog(r),
            () -> showRenameDialog(r),
            () -> act("favorite", Core.args("key", key)),
            () -> startCheck(Collections.singletonList(key), false),
            () -> confirm("Remove " + r.optString("title") + "?", "It is removed from RepoRoost (nothing changes on the server).", "Remove",
                    () -> act("remove", Core.args("key", key))),
        };
        for (int i = 0; i < labels.length; i++) {
            if (!update && labels[i].equals("Check now")) {
                continue; // already the main button
            }
            TextView b = smallButton(labels[i], i == labels.length - 1 ? look.error : look.fg);
            Runnable act = actions[i];
            b.setOnClickListener(v -> {
                d.dismiss();
                act.run();
            });
            moreBox.addView(b);
        }
        more.addView(moreBox);
        box.addView(more);
        if (side) {
            box.addView(divider(0));
            box.addView(notesBox);
        }

        // swipe the top of the sheet down (in landscape: the sheet to the right) to close it
        GestureDetector fling = new GestureDetector(this, new GestureDetector.SimpleOnGestureListener() {
            @Override public boolean onDown(MotionEvent e) { return true; }
            @Override public boolean onFling(MotionEvent a, MotionEvent b, float vx, float vy) {
                if (b == null || a == null) {
                    return false;
                }
                boolean away = side ? vx > 800 && b.getX() - a.getX() > dp(40) : vy > 800 && b.getY() - a.getY() > dp(40);
                if (away) {
                    d.dismiss();
                    return true;
                }
                return false;
            }
        });
        View.OnTouchListener closer = (v, e) -> fling.onTouchEvent(e);
        handle.setOnTouchListener(closer);
        head.setOnTouchListener(closer);

        if (side) {
            ScrollView all = new ScrollView(this);
            noFocusShade(all);
            all.setFillViewport(true);
            all.setBackground(bgd);
            all.addView(box);
            d.setContentView(all);
        } else {
            d.setContentView(box);
        }
        d.setCanceledOnTouchOutside(true);
        android.view.Window w = d.getWindow();
        if (w != null) {
            w.setBackgroundDrawable(new android.graphics.drawable.ColorDrawable(Color.TRANSPARENT));
            if (side) {
                int screenW = getResources().getDisplayMetrics().widthPixels;
                w.setGravity(Gravity.END | Gravity.FILL_VERTICAL);
                w.setLayout(Math.min(dp(440), screenW * 62 / 100), ViewGroup.LayoutParams.MATCH_PARENT);
                w.setWindowAnimations(R.style.SideSheetAnim); // in from the right edge
            } else {
                w.setGravity(Gravity.BOTTOM);
                w.setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
                w.setWindowAnimations(android.R.style.Animation_InputMethod); // slides up from the bottom
            }
        }
        if (!touch) {
            // a controller starts on Mark as seen / Check now (once the window is up: before that the
            // request can fail and the scroll view takes the focus instead)
            d.setOnShowListener(x -> main.requestFocus());
        }
        d.show();
    }

    private View divider(int marginTop) {
        View v = new View(this);
        v.setBackgroundColor(look.line);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 1);
        lp.setMargins(0, marginTop, 0, dp(14));
        v.setLayoutParams(lp);
        return v;
    }

    /** A button in the sheet: filled (navy, marigold in dark mode) or outlined. */
    private TextView sheetButton(String label, boolean primary) {
        TextView b = new TextView(this);
        b.setText(label);
        b.setTextSize(14);
        b.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        b.setGravity(Gravity.CENTER);
        b.setSingleLine(true);
        b.setTextColor(primary ? look.primaryFg : look.fg);
        b.setBackground(primary ? round(look.primary, 0, 12) : round(look.sheet, look.border, 12));
        // the filled button is navy (light: magenta ring) or marigold (dark: a white ring shows on it)
        focusRing(b, 12, primary && dark ? look.barFg : 0);
        return b;
    }

    private TextView smallButton(String label, int color) {
        TextView b = new TextView(this);
        b.setText(label);
        b.setTextSize(13);
        b.setTextColor(color);
        b.setGravity(Gravity.CENTER);
        b.setSingleLine(true);
        b.setPadding(dp(12), 0, dp(12), 0);
        b.setBackground(round(look.sheet, look.border, 10));
        focusRing(b, 10, 0);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(36));
        lp.setMarginEnd(dp(8));
        b.setLayoutParams(lp);
        return b;
    }

    /** Read the notes of `key` (not on bg: a check may be running there) into the sheet. */
    private void loadNotesInto(String key, TextView into) {
        into.setText("Reading the release notes\u2026");
        new Thread(() -> {
            JSONObject n = Core.run("notes", Core.args("key", key));
            ui.post(() -> {
                if (!isDestroyed()) {
                    into.setText(n.optBoolean("ok") ? n.optString("text").trim() : n.optString("message"));
                }
            });
        }, "RepoRoost notes").start();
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
                .setPositiveButton("Save", (dlg, w) -> act("setTags", Core.args("key", r.optString("key"), "text", input.getText().toString())))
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
                .setPositiveButton("Save", (dlg, w) -> act("rename", Core.args("key", r.optString("key"), "text", input.getText().toString())))
                .setNegativeButton("Cancel", null)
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
            call("export", Core.args("now", Core.now()), r -> {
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
            });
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
    void openUrl(String url) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
        } catch (ActivityNotFoundException e) {
            toast("No app can open " + url);
        }
    }

    /**
     * Obtainium's link that opens its Add App screen with the repository filled in (or that app's
     * page, if Obtainium already tracks it); null when no app on the phone opens obtainium:// links.
     * See https://wiki.obtainium.imranr.dev/deep_links/ (the manifest's queries make it visible).
     */
    private Intent obtainiumIntent(String repoUrl) {
        if (repoUrl.isEmpty()) {
            return null;
        }
        Uri uri = new Uri.Builder().scheme("obtainium").authority("add").appendQueryParameter("url", repoUrl).build();
        // its own task: Obtainium stays a separate app (in Recents, and Back returns here)
        Intent i = new Intent(Intent.ACTION_VIEW, uri).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        return i.resolveActivity(getPackageManager()) != null ? i : null;
    }

    private void openObtainium(Intent i) {
        try {
            startActivity(i);
        } catch (ActivityNotFoundException e) {
            toast("Obtainium is not installed.");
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

    View padded(View v) {
        LinearLayout box = new LinearLayout(this);
        box.setPadding(dp(20), dp(4), dp(20), 0);
        box.addView(v, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        return box;
    }

    ScrollView scroll(View v) {
        ScrollView s = new ScrollView(this);
        s.addView(v);
        return s;
    }

    TextView label(String text) {
        TextView t = new TextView(this);
        t.setText(text);
        t.setTextSize(14);
        t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setPadding(0, dp(14), 0, 0);
        return t;
    }

    TextView note(String text) {
        TextView t = new TextView(this);
        t.setText(text);
        t.setTextSize(12);
        t.setTextColor(subColor());
        t.setPadding(0, 0, 0, dp(6));
        return t;
    }

    Spinner spinner(String[] items) {
        Spinner sp = new Spinner(this);
        ArrayAdapter<String> a = new ArrayAdapter<>(this, android.R.layout.simple_spinner_item, items);
        a.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item);
        sp.setAdapter(a);
        return sp;
    }
}

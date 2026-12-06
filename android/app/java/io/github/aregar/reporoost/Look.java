package io.github.aregar.reporoost;

import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;

/**
 * The colours of the redesign (deep navy, marigold, magenta; see the design canvas) for light, dark
 * and black (OLED), and the few drawables the list needs.
 */
final class Look {
    final boolean dark;
    /** Navy app bar and tab band. */
    final int bar, barFg, barMuted;
    /** Screen, list and sheet backgrounds; text; muted text; lines; borders. */
    final int page, card, sheet, fg, muted, line, border, field;
    /** Marigold (the tab shown, update counts, the stripe), its text; magenta (new versions). */
    final int accent, accentFg, badge;
    /** Filled buttons. */
    final int primary, primaryFg;
    /** Error text. */
    final int error;

    private Look(boolean dark, int bar, int barMuted, int page, int card, int sheet, int fg, int muted, int line, int border, int field,
                 int badge, int primary, int primaryFg, int error) {
        this.dark = dark;
        this.bar = bar;
        this.barFg = 0xffffffff;
        this.barMuted = barMuted;
        this.page = page;
        this.card = card;
        this.sheet = sheet;
        this.fg = fg;
        this.muted = muted;
        this.line = line;
        this.border = border;
        this.field = field;
        this.accent = 0xffffb627;
        this.accentFg = 0xff1b1b1f;
        this.badge = badge;
        this.primary = primary;
        this.primaryFg = primaryFg;
        this.error = error;
    }

    static Look of(String theme, boolean dark) {
        if ("black".equals(theme)) {
            return new Look(true, 0xff000000, 0xff8f99b3, 0xff000000, 0xff000000, 0xff0b0e14, 0xffe8eaf0, 0xff8f97a8, 0xff1c2130,
                    0xff262c3a, 0xff0b0e14, 0xffe0457f, 0xffffb627, 0xff1b1b1f, 0xffff8a80);
        }
        if (dark) {
            return new Look(true, 0xff0a1020, 0xff8f99b3, 0xff12161f, 0xff1a1f2b, 0xff1a1f2b, 0xffe8eaf0, 0xff9aa3b8, 0xff2a3142,
                    0xff353e52, 0xff1a1f2b, 0xffe0457f, 0xffffb627, 0xff1b1b1f, 0xffff8a80);
        }
        return new Look(false, 0xff0f1a33, 0xffa4a9b5, 0xfff5f6f9, 0xffffffff, 0xffffffff, 0xff141a26, 0xff646a76, 0xffe3e5ea,
                0xffd1d3d8, 0xffffffff, 0xffc2185b, 0xff0f1a33, 0xffffffff, 0xffb00020);
    }

    /** Sky, the default highlight in black mode is a deeper blue than in dark mode. */
    int blackSky() {
        return 0xff0d1a2e;
    }

    /** Two letters for a project's avatar ("obs-studio" -> "OS", "PowerToys" -> "PT", "ollama" -> "OL"). */
    static String initials(String name) {
        String[] words = name.replace("★", "").trim().split("[^\\p{L}\\p{N}]+");
        java.util.List<String> w = new java.util.ArrayList<>();
        for (String x : words) {
            if (!x.isEmpty()) {
                w.add(x);
            }
        }
        if (w.isEmpty()) {
            return "?";
        }
        if (w.size() >= 2) {
            return (w.get(0).substring(0, 1) + w.get(1).substring(0, 1)).toUpperCase();
        }
        String one = w.get(0);
        StringBuilder caps = new StringBuilder();
        for (char c : one.toCharArray()) {
            if (Character.isUpperCase(c) && caps.length() < 2) {
                caps.append(c);
            }
        }
        if (caps.length() == 2) {
            return caps.toString();
        }
        return one.substring(0, Math.min(2, one.length())).toUpperCase();
    }

    /** A steady colour for a project's avatar (the same name always gets the same one). */
    static int avatarColor(String name) {
        int[] colors = {0xff2b2f36, 0xff0f6cbd, 0xff5b3fa0, 0xff1f7a4d, 0xffa5144d, 0xff8a5a00, 0xff1d4f7a, 0xff6b3a2e};
        long h = 5381;
        for (byte b : name.getBytes(java.nio.charset.StandardCharsets.UTF_8)) {
            h = ((h * 33) ^ (b & 0xff)) & 0xffffffffL;
        }
        return colors[(int) (h % colors.length)];
    }

    /** A row background: a fill, with an optional stripe on the left edge (rows with an update). */
    static final class RowBackground extends Drawable {
        private final Paint paint = new Paint();
        private final int fill, stripe, width;

        RowBackground(int fill, int stripe, int width) {
            this.fill = fill;
            this.stripe = stripe;
            this.width = width;
        }

        @Override
        public void draw(Canvas c) {
            Rect b = getBounds();
            paint.setColor(fill);
            c.drawRect(b, paint);
            if (stripe != 0) {
                paint.setColor(stripe);
                c.drawRect(b.left, b.top, b.left + width, b.bottom, paint);
            }
        }

        @Override public void setAlpha(int a) {}
        @Override public void setColorFilter(ColorFilter f) {}
        @Override public int getOpacity() { return PixelFormat.OPAQUE; }
    }

    /** A rounded square with a project's initials. */
    static final class Avatar extends Drawable {
        private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint text = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final String letters;

        Avatar(String name, float textSize) {
            letters = initials(name);
            fill.setColor(avatarColor(name));
            text.setColor(0xffffffff);
            text.setTextSize(textSize);
            text.setTypeface(Typeface.DEFAULT_BOLD);
            text.setTextAlign(Paint.Align.CENTER);
        }

        @Override
        public void draw(Canvas c) {
            Rect b = getBounds();
            float r = b.width() * 0.28f;
            c.drawRoundRect(new RectF(b), r, r, fill);
            Paint.FontMetrics fm = text.getFontMetrics();
            c.drawText(letters, b.exactCenterX(), b.exactCenterY() - (fm.ascent + fm.descent) / 2, text);
        }

        @Override public void setAlpha(int a) {}
        @Override public void setColorFilter(ColorFilter f) {}
        @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
    }
}

package io.github.aregar.reporoost;

import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.Point;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.util.TypedValue;
import android.view.View;

/** What drag and drop draws: the pill that follows the finger, and the line where a project would land. */
final class DragViews {
    private DragViews() {}

    private static int dp(View v, float value) {
        return Math.round(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, value, v.getResources().getDisplayMetrics()));
    }

    /** A small pill with the project's name, held above the fingertip so the row or tab under the
     *  finger stays visible. */
    static final class NameShadow extends View.DragShadowBuilder {
        private final String text;
        private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint ink = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final int w, h, lift, pad;

        NameShadow(View row, String title, boolean dark) {
            super(row);
            text = title.length() > 32 ? title.substring(0, 31) + "…" : title;
            fill.setColor(dark ? 0xf0ffb627 : 0xf00f1a33); // marigold in dark mode, navy in light
            ink.setColor(dark ? 0xff1b1b1f : 0xffffffff);
            ink.setTextSize(dp(row, 15));
            ink.setTypeface(Typeface.DEFAULT_BOLD);
            pad = dp(row, 16);
            w = (int) ink.measureText(text) + 2 * pad;
            h = dp(row, 40);
            lift = dp(row, 28);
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
            c.drawText(text, pad, h / 2f - (fm.ascent + fm.descent) / 2f, ink);
        }
    }

    /** The line that shows where a dragged project would land (above a row, or under the last one). */
    static final class DropLine extends Drawable {
        private final boolean bottom;
        private final int thickness;
        private final Paint paint = new Paint();

        DropLine(boolean bottom, boolean dark, int thickness) {
            this.bottom = bottom;
            this.thickness = thickness;
            paint.setColor(dark ? 0xffffb627 : 0xffc2185b); // where it lands: marigold / magenta
        }

        @Override
        public void draw(Canvas c) {
            Rect r = getBounds();
            c.drawRect(r.left, bottom ? r.bottom - thickness : r.top, r.right, bottom ? r.bottom : r.top + thickness, paint);
        }

        @Override public void setAlpha(int alpha) { paint.setAlpha(alpha); }
        @Override public void setColorFilter(ColorFilter cf) { paint.setColorFilter(cf); }
        @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
    }
}

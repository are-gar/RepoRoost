package io.github.aregar.reporoost;

import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.util.TypedValue;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.animation.DecelerateInterpolator;
import android.widget.FrameLayout;

/**
 * Pull down to refresh, without AndroidX (the APK is built from android.jar alone). Wraps the list:
 * when the list is at its top, dragging down pulls a round spinner in from the top edge; letting go
 * past the trigger distance calls the listener and keeps the spinner turning until
 * {@link #setRefreshing}(false). The spinner is drawn over the content; the content does not move.
 */
final class PullToRefresh extends FrameLayout {
    interface Listener {
        void onRefresh();
    }

    private final View target;
    private final int slop;
    private final float size, trigger, maxPull, rest, stroke;
    private final Paint disc = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint ring = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint arc = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final RectF oval = new RectF();
    private Listener listener;

    private float startX, startY;
    private boolean dragging, armed, refreshing;
    /** How far the spinner has come down (px); 0 = hidden. */
    private float pull;
    private float spin;
    private ValueAnimator move, turn;

    PullToRefresh(Context ctx, View target, boolean dark) {
        super(ctx);
        this.target = target;
        slop = ViewConfiguration.get(ctx).getScaledTouchSlop();
        size = px(40);
        trigger = px(64);
        maxPull = px(112);
        rest = px(60);
        stroke = px(2.5f);
        disc.setColor(dark ? 0xff1a1f2b : 0xffffffff);
        ring.setStyle(Paint.Style.STROKE);
        ring.setStrokeWidth(px(1));
        ring.setColor(dark ? 0xff353e52 : 0xffd1d3d8);
        arc.setStyle(Paint.Style.STROKE);
        arc.setStrokeWidth(stroke);
        arc.setStrokeCap(Paint.Cap.ROUND);
        arc.setColor(dark ? 0xffffb627 : 0xff0f1a33);
        setWillNotDraw(false);
    }

    private float px(float dp) {
        return TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, dp, getResources().getDisplayMetrics());
    }

    void setOnRefresh(Listener l) {
        listener = l;
    }

    boolean isRefreshing() {
        return refreshing;
    }

    /** Show the turning spinner (true) or put it away (false). */
    void setRefreshing(boolean on) {
        if (on == refreshing) {
            if (!on && pull > 0 && !dragging) {
                animateTo(0); // a pull that did not trigger, or a refresh refused at once
            }
            return;
        }
        refreshing = on;
        if (on) {
            animateTo(rest);
            if (turn == null) {
                turn = ValueAnimator.ofFloat(0, 360);
                turn.setDuration(900);
                turn.setRepeatCount(ValueAnimator.INFINITE);
                turn.setInterpolator(null);
                turn.addUpdateListener(a -> {
                    spin = (float) a.getAnimatedValue();
                    invalidate();
                });
            }
            turn.start();
        } else {
            if (turn != null) {
                turn.cancel();
            }
            animateTo(0);
        }
    }

    private void animateTo(float to) {
        if (move != null) {
            move.cancel();
        }
        move = ValueAnimator.ofFloat(pull, to);
        move.setDuration(200);
        move.setInterpolator(new DecelerateInterpolator());
        move.addUpdateListener(a -> {
            pull = (float) a.getAnimatedValue();
            invalidate();
        });
        move.start();
    }

    /** The list at its top (or empty), so a downward drag is a pull rather than a scroll. */
    private boolean atTop() {
        return !target.canScrollVertically(-1);
    }

    /** A downward drag far enough, mostly vertical, starting with the list at its top. */
    private boolean startsPull(MotionEvent e) {
        float dy = e.getY() - startY, dx = e.getX() - startX;
        return dy > slop && dy > 1.5f * Math.abs(dx) && atTop();
    }

    // The list asks its parents not to intercept as soon as it starts a scroll, which would also stop
    // a pull at the top; ignore that (we only take over downward drags with the list at its top).
    @Override
    public void requestDisallowInterceptTouchEvent(boolean disallow) {}

    @Override
    public boolean onInterceptTouchEvent(MotionEvent e) {
        if (!isEnabled() || refreshing) {
            return false;
        }
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                startX = e.getX();
                startY = e.getY();
                dragging = false;
                break;
            case MotionEvent.ACTION_MOVE:
                if (!dragging && startsPull(e)) {
                    beginPull(e);
                }
                break;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
                dragging = false;
                break;
            default:
                break;
        }
        return dragging;
    }

    private void beginPull(MotionEvent e) {
        dragging = true;
        armed = false;
        startY = e.getY() - slop; // count from where the pull began, without a jump
        if (move != null) {
            move.cancel();
        }
    }

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        if (!isEnabled() || refreshing) {
            return false;
        }
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                // nothing under the finger took it (e.g. the empty-list text): watch for a pull here
                startX = e.getX();
                startY = e.getY();
                dragging = false;
                return true;
            case MotionEvent.ACTION_MOVE: {
                if (!dragging) {
                    if (!startsPull(e)) {
                        return true;
                    }
                    beginPull(e);
                }
                float dy = Math.max(0, e.getY() - startY);
                // follows the finger at about half speed up to the trigger, then eases off towards maxPull
                float lin = dy * 0.55f;
                float extra = maxPull - trigger;
                pull = lin <= trigger ? lin : trigger + extra * (1 - (float) Math.exp(-(lin - trigger) / extra));
                boolean past = pull >= trigger;
                if (past != armed) {
                    armed = past;
                    if (past) {
                        performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK);
                    }
                }
                invalidate();
                return true;
            }
            case MotionEvent.ACTION_UP:
                if (dragging) {
                    dragging = false;
                    if (pull >= trigger) {
                        setRefreshing(true);
                        if (listener != null) {
                            listener.onRefresh();
                        }
                    } else {
                        animateTo(0);
                    }
                }
                return true;
            case MotionEvent.ACTION_CANCEL:
                if (dragging) {
                    dragging = false;
                    animateTo(0);
                }
                return true;
            default:
                return true;
        }
    }

    @Override
    protected void dispatchDraw(Canvas canvas) {
        super.dispatchDraw(canvas);
        if (pull <= 0) {
            return;
        }
        float r = size / 2;
        float cx = getWidth() / 2f;
        float cy = pull - r; // the disc's bottom edge sits at `pull`
        float progress = Math.min(1f, pull / trigger);
        int alpha = refreshing ? 255 : (int) (90 + 165 * progress);
        disc.setAlpha(255);
        canvas.drawCircle(cx, cy, r, disc);
        canvas.drawCircle(cx, cy, r, ring);
        float inner = r - px(10);
        oval.set(cx - inner, cy - inner, cx + inner, cy + inner);
        arc.setAlpha(alpha);
        if (refreshing) {
            float sweep = 60 + 200 * (float) Math.abs(Math.sin(Math.toRadians(spin)));
            canvas.drawArc(oval, spin * 2 - 90, sweep, false, arc);
        } else {
            // fills up as the pull nears the trigger; turns with the finger
            canvas.drawArc(oval, -90 + pull * 1.2f, 20 + 280 * progress, false, arc);
        }
    }
}

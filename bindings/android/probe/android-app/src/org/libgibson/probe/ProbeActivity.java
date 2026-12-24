package org.libgibson.probe;

import android.app.Activity;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Typeface;
import android.os.Build;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Local-only, stateless headless demonstration. Native widgets own interaction. */
public final class ProbeActivity extends Activity {
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private int generation;
    private boolean destroyed, inFlight;
    private TextView status;
    private Instrument instrument;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(0xff101418);
        root.setOnApplyWindowInsetsListener(new View.OnApplyWindowInsetsListener() {
            @Override public WindowInsets onApplyWindowInsets(View view, WindowInsets insets) {
            int left, top, right, bottom;
            if (Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets bars = insets.getInsets(WindowInsets.Type.systemBars());
                left = bars.left; top = bars.top; right = bars.right; bottom = bars.bottom;
            } else {
                left = insets.getSystemWindowInsetLeft(); top = insets.getSystemWindowInsetTop();
                right = insets.getSystemWindowInsetRight(); bottom = insets.getSystemWindowInsetBottom();
            }
            view.setPadding(left + dp(16), top + dp(16), right + dp(16), bottom + dp(16));
            return insets;
            }
        });
        TextView title = new TextView(this);
        title.setText("LIBGIBSON / HEADLESS PROBE");
        title.setTextColor(0xff46dc8c);
        title.setTextSize(21);
        root.addView(title);
        status = new TextView(this);
        status.setText("Preparing native frame…");
        status.setTextColor(Color.WHITE);
        status.setTextSize(16);
        root.addView(status);
        instrument = new Instrument();
        root.addView(instrument, new LinearLayout.LayoutParams(-1, 0, 1));
        LinearLayout actions = new LinearLayout(this);
        actions.setGravity(Gravity.CENTER);
        for (final int key : new int[]{'A', 'B'}) {
            Button b = new Button(this);
            b.setText("Inject " + (char)key);
            b.setMinHeight(dp(48));
            b.setOnClickListener(new View.OnClickListener() {
                @Override public void onClick(View v) { request(key); }
            });
            actions.addView(b, new LinearLayout.LayoutParams(0, -2, 1));
        }
        root.addView(actions);
        setContentView(root);
        root.requestApplyInsets();
        request('A');
    }

    private int dp(int n) { return (int)(getResources().getDisplayMetrics().density * n + .5f); }

    private void request(final int key) {
        if (destroyed || inFlight) return;
        inFlight = true;
        final int ticket = ++generation;
        status.setText("Rendering…");
        // One in-flight native frame; excess taps are refused, not queued.
        worker.execute(new Runnable() {
            @Override public void run() {
            if (Thread.currentThread().isInterrupted()) return;
            try {
                final GibsonProbe.Frame frame = GibsonProbe.frame(20, 4, key);
                runOnUiThread(new Runnable() {
                    @Override public void run() {
                    if (destroyed || ticket != generation) return;
                    inFlight = false;
                    instrument.show(frame);
                    status.setText("Native frame " + frame.cols + " × " + frame.rows +
                            " • injected " + (char)frame.acceptedKey + " received");
                    }
                });
            } catch (final RuntimeException | LinkageError error) {
                runOnUiThread(new Runnable() {
                    @Override public void run() {
                    if (destroyed || ticket != generation) return;
                    inFlight = false;
                    instrument.show(null);
                    status.setText("Native probe failed: " + error.getClass().getSimpleName());
                    }
                });
            }
            }
        });
    }

    @Override protected void onDestroy() {
        destroyed = true;
        ++generation;
        worker.shutdownNow();
        super.onDestroy();
    }

    final class Instrument extends View {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private GibsonProbe.Frame frame;
        Instrument() {
            super(ProbeActivity.this);
            setContentDescription("Local native Gibson framebuffer fixture");
        }
        void show(GibsonProbe.Frame next) { frame = next; invalidate(); }

        private int color(int type, int rgb, int fallback) {
            return type == 18 ? (0xff000000 | rgb) : fallback;
        }
        @Override protected void onDraw(Canvas canvas) {
            super.onDraw(canvas);
            if (frame == null) return;
            float cellW = getWidth() / (float)frame.cols;
            float cellH = Math.min(getHeight() / (float)frame.rows, cellW * 1.8f);
            float top = (getHeight() - cellH * frame.rows) / 2f;
            for (int i = 0; i < frame.cells.size(); i++) {
                GibsonProbe.Cell c = frame.cells.get(i);
                float x = (i % frame.cols) * cellW, y = top + (i / frame.cols) * cellH;
                paint.setColor(color(c.bgType, c.bgRgb, 0xff101418));
                canvas.drawRect(x, y, x + cellW, y + cellH, paint);
            }
            for (int i = 0; i < frame.cells.size(); i++) {
                GibsonProbe.Cell c = frame.cells.get(i);
                if (c.continuation() || c.glyph.isEmpty()) continue;
                float x = (i % frame.cols) * cellW, y = top + (i / frame.cols) * cellH;
                paint.setColor(color(c.fgType, c.fgRgb, Color.WHITE));
                paint.setTypeface(Typeface.create(Typeface.MONOSPACE,
                        (c.styles & 1) != 0 ? Typeface.BOLD : Typeface.NORMAL));
                paint.setTextSize(cellH * .8f);
                paint.setTextAlign(Paint.Align.CENTER);
                float width = cellW * Math.max(1, c.width);
                int save = canvas.save();
                canvas.clipRect(x, y, x + width, y + cellH);
                canvas.drawText(c.glyph, x + width / 2f,
                        y + (cellH - paint.ascent() - paint.descent()) / 2f, paint);
                canvas.restoreToCount(save);
            }
        }
    }
}

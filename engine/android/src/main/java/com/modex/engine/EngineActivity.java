package com.modex.engine;

import android.app.Activity;
import android.os.Bundle;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.os.Handler;
import android.os.Looper;

/**
 * Minimal Activity that hosts a SurfaceView, loads libengine_app.so,
 * and drives the Rust engine via JNI exports.
 */
public class EngineActivity extends Activity implements SurfaceHolder.Callback {
    static {
        System.loadLibrary("engine_app");
    }

    private native int engine_android_init(Surface surface, int width, int height);
    private native int engine_android_frame();
    private native void engine_android_touch(int action, int id, float x, float y);
    private native void engine_android_resize(int width, int height);
    private native void engine_android_shutdown();

    private SurfaceView surfaceView;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private boolean running = false;
    private int frames = 0;
    private long lastFpsTime = 0;
    private float fps = 0f;
    private final Paint fpsPaint = new Paint();

    private final Runnable frameLoop = new Runnable() {
        @Override public void run() {
            if (!running) return;
            int r = engine_android_frame();
            if (r >= 0) frames++;
            long now = System.currentTimeMillis();
            if (now - lastFpsTime >= 500) {
                fps = frames * 1000f / Math.max(1, now - lastFpsTime);
                frames = 0;
                lastFpsTime = now;
            }
            // Overlay FPS text on the SurfaceView via a software canvas when possible.
            SurfaceHolder holder = surfaceView.getHolder();
            if (holder.getSurface() != null && holder.getSurface().isValid()) {
                // EGL owns the surface; we only track FPS in native / log.
            }
            handler.postDelayed(this, 16);
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        fpsPaint.setColor(Color.GREEN);
        fpsPaint.setTextSize(48f);
        surfaceView = new SurfaceView(this);
        surfaceView.getHolder().addCallback(this);
        setContentView(surfaceView);
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        // wait for surfaceChanged for size
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        Surface surface = holder.getSurface();
        int rc = engine_android_init(surface, width, height);
        if (rc == 0) {
            running = true;
            lastFpsTime = System.currentTimeMillis();
            handler.post(frameLoop);
        }
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        running = false;
        handler.removeCallbacks(frameLoop);
        engine_android_shutdown();
    }

    @Override
    public boolean onTouchEvent(MotionEvent event) {
        int action = event.getActionMasked();
        int index = event.getActionIndex();
        int id = event.getPointerId(index);
        float x = event.getX(index);
        float y = event.getY(index);
        engine_android_touch(action, id, x, y);
        return true;
    }

    @Override
    protected void onDestroy() {
        running = false;
        handler.removeCallbacks(frameLoop);
        engine_android_shutdown();
        super.onDestroy();
    }
}

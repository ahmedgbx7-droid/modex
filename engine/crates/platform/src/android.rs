//! Android NativeActivity glue: window handle, touch conversion, FPS shell.
//! Compiled only with `cfg(target_os = "android")`.

#![allow(dead_code, non_snake_case, non_camel_case_types, clippy::all)]

use crate::{TouchEvent, TouchPoint, ViewportSurface};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

static RUNNING: AtomicBool = AtomicBool::new(false);

const AMOTION_EVENT_ACTION_DOWN: i32 = 0;
const AMOTION_EVENT_ACTION_UP: i32 = 1;
const AMOTION_EVENT_ACTION_MOVE: i32 = 2;
const AMOTION_EVENT_ACTION_CANCEL: i32 = 3;
const AMOTION_EVENT_ACTION_POINTER_DOWN: i32 = 5;
const AMOTION_EVENT_ACTION_POINTER_UP: i32 = 6;

/// Tracks FPS / frame time while the activity is alive.
pub struct AndroidShell {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub frame_ms: f32,
    frames: u64,
    last_fps_time: Instant,
    fps_accum: u32,
}

impl AndroidShell {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            fps: 0.0,
            frame_ms: 0.0,
            frames: 0,
            last_fps_time: Instant::now(),
            fps_accum: 0,
        }
    }

    pub fn tick_fps(&mut self, frame_ms: f32) {
        self.frame_ms = frame_ms;
        self.frames = self.frames.wrapping_add(1);
        self.fps_accum += 1;
        let elapsed = self.last_fps_time.elapsed().as_secs_f32();
        if elapsed >= 0.5 {
            self.fps = self.fps_accum as f32 / elapsed;
            self.fps_accum = 0;
            self.last_fps_time = Instant::now();
        }
    }
}

/// Convert a raw motion action into a TouchEvent.
pub fn motion_to_touch(action: i32, pointer_id: u64, x: f32, y: f32) -> Option<TouchEvent> {
    let point = TouchPoint { id: pointer_id, x, y };
    match action & 0xff {
        AMOTION_EVENT_ACTION_DOWN | AMOTION_EVENT_ACTION_POINTER_DOWN => Some(TouchEvent::Down(point)),
        AMOTION_EVENT_ACTION_MOVE => Some(TouchEvent::Move(point)),
        AMOTION_EVENT_ACTION_UP | AMOTION_EVENT_ACTION_POINTER_UP => Some(TouchEvent::Up(point)),
        AMOTION_EVENT_ACTION_CANCEL => Some(TouchEvent::Cancel),
        _ => None,
    }
}

/// Drive a ViewportSurface until stop_loop() is called.
pub fn run_loop(width: u32, height: u32, surface: &mut dyn ViewportSurface) {
    surface.resize(width, height);
    let mut shell = AndroidShell::new(width, height);
    RUNNING.store(true, Ordering::SeqCst);
    let start = Instant::now();
    while RUNNING.load(Ordering::SeqCst) && start.elapsed().as_secs() < 3600 {
        let t0 = Instant::now();
        let _ = surface.draw();
        shell.tick_fps(t0.elapsed().as_secs_f32() * 1000.0);
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
}

pub fn stop_loop() {
    RUNNING.store(false, Ordering::SeqCst);
}

pub fn is_running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

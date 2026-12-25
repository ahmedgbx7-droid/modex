//! Small platform-neutral input types used by the phone editor.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchPoint {
    pub id: u64,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TouchEvent {
    Down(TouchPoint),
    Move(TouchPoint),
    Up(TouchPoint),
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewportGesture {
    Orbit,
    Pan,
    Zoom,
}

/// Backend hook for an Android/GLES surface. The Android shell can feed touch
/// events here without coupling the editor core to an Android UI toolkit.
pub trait ViewportSurface {
    fn resize(&mut self, width: u32, height: u32);
    fn draw(&mut self) -> Result<(), String>;
    fn touch(&mut self, event: TouchEvent);
}

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::*;

/// Demo surface used until the real editor viewport is ready.
/// Tracks frames and last touch; GLES clear lives in the app layer.
#[derive(Default)]
pub struct DemoViewport {
    pub width: u32,
    pub height: u32,
    pub frames: u64,
    pub last_touch: Option<TouchEvent>,
}

impl ViewportSurface for DemoViewport {
    fn resize(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
    }

    fn draw(&mut self) -> Result<(), String> {
        self.frames = self.frames.wrapping_add(1);
        Ok(())
    }

    fn touch(&mut self, event: TouchEvent) {
        self.last_touch = Some(event);
    }
}

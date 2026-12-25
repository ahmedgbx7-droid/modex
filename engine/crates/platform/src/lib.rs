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

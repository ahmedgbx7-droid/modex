//! An EGL context on a window or on a tiny offscreen pbuffer.

use crate::gl::{Egl, Library, P};
use std::ptr::null_mut;

#[derive(Debug)]
pub enum EglError {
    Load(String),
    NoDisplay,
    InitFailed,
    NoConfig,
    SurfaceFailed,
    ContextFailed,
    MakeCurrentFailed,
    SwapFailed,
}

impl std::fmt::Display for EglError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for EglError {}

pub struct EglContext {
    api: Egl,
    display: P,
    context: P,
    surface: P,
    pub width: u32,
    pub height: u32,
    pub is_pbuffer: bool,
}

impl EglContext {
    pub fn new_window(window: P, width: u32, height: u32) -> Result<Self, EglError> {
        Self::create(Some(window), width, height)
    }

    /// Offscreen: frames are drawn into the renderer's own framebuffer.
    pub fn new_pbuffer(width: u32, height: u32) -> Result<Self, EglError> {
        Self::create(None, width, height)
    }

    fn create(window: Option<P>, width: u32, height: u32) -> Result<Self, EglError> {
        let lib = Library::open(&["libEGL.so.1", "libEGL.so"]).map_err(EglError::Load)?;
        let api = Egl::load(&lib).map_err(EglError::Load)?;
        unsafe {
            // Headless CI (Mesa llvmpipe): ENGINE_EGL_SURFACELESS=1 uses the surfaceless platform.
            // The symbol is optional so older Android EGL (API < 26) still uses eglGetDisplay.
            let mut display = null_mut();
            if std::env::var("ENGINE_EGL_SURFACELESS").is_ok() {
                const EGL_PLATFORM_SURFACELESS_MESA: isize = 0x31DD;
                type GetPlat = unsafe extern "C" fn(isize, P, *const isize) -> P;
                if let Some(fp) = lib.symbol_optional("eglGetPlatformDisplay") {
                    let get_platform: GetPlat = std::mem::transmute(fp);
                    display = get_platform(EGL_PLATFORM_SURFACELESS_MESA, null_mut(), std::ptr::null());
                }
            }
            if display.is_null() {
                display = (api.get_display)(null_mut());
            }
            if display.is_null() {
                return Err(EglError::NoDisplay);
            }
            let (mut major, mut minor) = (0, 0);
            if (api.initialize)(display, &mut major, &mut minor) != 1 {
                return Err(EglError::InitFailed);
            }
            // SURFACE_TYPE window/pbuffer, RENDERABLE_TYPE ES3, RGBA8.
            let kind = if window.is_some() { 4 } else { 1 };
            let attributes = [0x3033, kind, 0x3040, 0x40, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3021, 8, 0x3038];
            let (mut config, mut count) = (null_mut(), 0);
            if (api.choose_config)(display, attributes.as_ptr(), &mut config, 1, &mut count) != 1 || count < 1 {
                return Err(EglError::NoConfig);
            }
            let surface = match window {
                Some(w) => (api.window_surface)(display, config, w, std::ptr::null()),
                None => (api.pbuffer_surface)(display, config, [0x3057, 1, 0x3056, 1, 0x3038].as_ptr()),
            };
            if surface.is_null() {
                return Err(EglError::SurfaceFailed);
            }
            let context = (api.create_context)(display, config, null_mut(), [0x3098, 3, 0x3038].as_ptr());
            if context.is_null() {
                return Err(EglError::ContextFailed);
            }
            let this = Self { api, display, context, surface, width, height, is_pbuffer: window.is_none() };
            this.make_current()?;
            Ok(this)
        }
    }

    pub fn make_current(&self) -> Result<(), EglError> {
        let ok = unsafe { (self.api.make_current)(self.display, self.surface, self.surface, self.context) };
        if ok == 1 { Ok(()) } else { Err(EglError::MakeCurrentFailed) }
    }

    pub fn swap_buffers(&self) -> Result<(), EglError> {
        if self.is_pbuffer {
            return Ok(());
        }
        let ok = unsafe { (self.api.swap_buffers)(self.display, self.surface) };
        if ok == 1 { Ok(()) } else { Err(EglError::SwapFailed) }
    }
}

impl Drop for EglContext {
    fn drop(&mut self) {
        // The display is shared by the process, so it is not terminated here.
        unsafe {
            (self.api.make_current)(self.display, null_mut(), null_mut(), null_mut());
            (self.api.destroy_context)(self.display, self.context);
            (self.api.destroy_surface)(self.display, self.surface);
        }
    }
}

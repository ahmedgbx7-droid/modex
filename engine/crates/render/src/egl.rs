//! EGL window + offscreen pbuffer (R1). Android links libEGL; desktop is a stub.
#![allow(non_camel_case_types, dead_code)]
use std::os::raw::{c_int, c_void};
pub type EGLBoolean=c_int; pub type EGLint=c_int;
pub type EGLDisplay=*mut c_void; pub type EGLConfig=*mut c_void;
pub type EGLSurface=*mut c_void; pub type EGLContext=*mut c_void;
pub type EGLNativeWindowType=*mut c_void;
pub const EGL_TRUE:EGLBoolean=1; pub const EGL_FALSE:EGLBoolean=0;
pub const EGL_DEFAULT_DISPLAY:EGLDisplay=std::ptr::null_mut();
pub const EGL_NO_DISPLAY:EGLDisplay=std::ptr::null_mut();
pub const EGL_NO_SURFACE:EGLSurface=std::ptr::null_mut();
pub const EGL_NO_CONTEXT:EGLContext=std::ptr::null_mut();
pub const EGL_SURFACE_TYPE:EGLint=0x3033; pub const EGL_WINDOW_BIT:EGLint=0x0004;
pub const EGL_PBUFFER_BIT:EGLint=0x0001; pub const EGL_RENDERABLE_TYPE:EGLint=0x3040;
pub const EGL_OPENGL_ES2_BIT:EGLint=0x0004; pub const EGL_OPENGL_ES3_BIT:EGLint=0x0040;
pub const EGL_RED_SIZE:EGLint=0x3024; pub const EGL_GREEN_SIZE:EGLint=0x3023;
pub const EGL_BLUE_SIZE:EGLint=0x3022; pub const EGL_ALPHA_SIZE:EGLint=0x3021;
pub const EGL_DEPTH_SIZE:EGLint=0x3025; pub const EGL_NONE:EGLint=0x3038;
pub const EGL_WIDTH:EGLint=0x3057; pub const EGL_HEIGHT:EGLint=0x3056;
pub const EGL_CONTEXT_CLIENT_VERSION:EGLint=0x3098;
#[cfg(target_os="android")]
#[link(name="EGL")]
extern "C" {
    fn eglGetDisplay(id:EGLDisplay)->EGLDisplay;
    fn eglInitialize(d:EGLDisplay,maj:*mut EGLint,min:*mut EGLint)->EGLBoolean;
    fn eglTerminate(d:EGLDisplay)->EGLBoolean;
    fn eglChooseConfig(d:EGLDisplay,a:*const EGLint,c:*mut EGLConfig,n:EGLint,out:*mut EGLint)->EGLBoolean;
    fn eglCreateWindowSurface(d:EGLDisplay,c:EGLConfig,w:EGLNativeWindowType,a:*const EGLint)->EGLSurface;
    fn eglCreatePbufferSurface(d:EGLDisplay,c:EGLConfig,a:*const EGLint)->EGLSurface;
    fn eglCreateContext(d:EGLDisplay,c:EGLConfig,share:EGLContext,a:*const EGLint)->EGLContext;
    fn eglMakeCurrent(d:EGLDisplay,draw:EGLSurface,read:EGLSurface,ctx:EGLContext)->EGLBoolean;
    fn eglSwapBuffers(d:EGLDisplay,s:EGLSurface)->EGLBoolean;
    fn eglDestroySurface(d:EGLDisplay,s:EGLSurface)->EGLBoolean;
    fn eglDestroyContext(d:EGLDisplay,c:EGLContext)->EGLBoolean;
}
#[derive(Debug)] pub enum EglError { NoDisplay, InitFailed, NoConfig, SurfaceFailed, ContextFailed, MakeCurrentFailed, SwapFailed }
impl std::fmt::Display for EglError { fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{write!(f,"{self:?}")} }
impl std::error::Error for EglError {}
pub struct EglContext {
    pub display:EGLDisplay, pub config:EGLConfig, pub context:EGLContext, pub surface:EGLSurface,
    pub width:u32, pub height:u32, pub is_pbuffer:bool,
}
impl EglContext {
    #[cfg(target_os="android")]
    pub fn new_window(win:EGLNativeWindowType,w:u32,h:u32)->Result<Self,EglError>{ unsafe{create(Some(win),w,h)} }
    #[cfg(target_os="android")]
    pub fn new_pbuffer(w:u32,h:u32)->Result<Self,EglError>{ unsafe{create(None,w,h)} }
    #[cfg(not(target_os="android"))]
    pub fn new_window(_:EGLNativeWindowType,w:u32,h:u32)->Result<Self,EglError>{ Ok(Self::stub(w,h,false)) }
    #[cfg(not(target_os="android"))]
    pub fn new_pbuffer(w:u32,h:u32)->Result<Self,EglError>{ Ok(Self::stub(w,h,true)) }
    #[cfg(not(target_os="android"))]
    fn stub(w:u32,h:u32,pb:bool)->Self {
        Self{display:std::ptr::null_mut(),config:std::ptr::null_mut(),context:std::ptr::null_mut(),surface:std::ptr::null_mut(),width:w,height:h,is_pbuffer:pb}
    }
    pub fn make_current(&self)->Result<(),EglError> {
        #[cfg(target_os="android")] unsafe {
            if eglMakeCurrent(self.display,self.surface,self.surface,self.context)!=EGL_TRUE { return Err(EglError::MakeCurrentFailed); }
        }
        Ok(())
    }
    pub fn swap_buffers(&self)->Result<(),EglError> {
        #[cfg(target_os="android")] unsafe {
            if !self.is_pbuffer && eglSwapBuffers(self.display,self.surface)!=EGL_TRUE { return Err(EglError::SwapFailed); }
        }
        Ok(())
    }
}
#[cfg(target_os="android")]
unsafe fn create(window:Option<EGLNativeWindowType>,w:u32,h:u32)->Result<EglContext,EglError> {
    let display=eglGetDisplay(EGL_DEFAULT_DISPLAY);
    if display.is_null(){ return Err(EglError::NoDisplay); }
    let mut maj=0; let mut min=0;
    if eglInitialize(display,&mut maj,&mut min)!=EGL_TRUE { return Err(EglError::InitFailed); }
    let st=if window.is_some(){EGL_WINDOW_BIT}else{EGL_PBUFFER_BIT};
    let attribs=[EGL_SURFACE_TYPE,st,EGL_RENDERABLE_TYPE,EGL_OPENGL_ES3_BIT|EGL_OPENGL_ES2_BIT,
        EGL_RED_SIZE,8,EGL_GREEN_SIZE,8,EGL_BLUE_SIZE,8,EGL_ALPHA_SIZE,8,EGL_DEPTH_SIZE,24,EGL_NONE];
    let mut config=std::ptr::null_mut(); let mut num=0;
    if eglChooseConfig(display,attribs.as_ptr(),&mut config,1,&mut num)!=EGL_TRUE||num<1 { return Err(EglError::NoConfig); }
    let surface=if let Some(win)=window {
        eglCreateWindowSurface(display,config,win,std::ptr::null())
    } else {
        let pb=[EGL_WIDTH,w as EGLint,EGL_HEIGHT,h as EGLint,EGL_NONE];
        eglCreatePbufferSurface(display,config,pb.as_ptr())
    };
    if surface.is_null(){ return Err(EglError::SurfaceFailed); }
    let ctx_a=[EGL_CONTEXT_CLIENT_VERSION,3,EGL_NONE];
    let context=eglCreateContext(display,config,EGL_NO_CONTEXT,ctx_a.as_ptr());
    if context.is_null(){ eglDestroySurface(display,surface); return Err(EglError::ContextFailed); }
    if eglMakeCurrent(display,surface,surface,context)!=EGL_TRUE {
        eglDestroyContext(display,context); eglDestroySurface(display,surface); return Err(EglError::MakeCurrentFailed);
    }
    Ok(EglContext{display,config,context,surface,width:w,height:h,is_pbuffer:window.is_none()})
}
impl Drop for EglContext {
    fn drop(&mut self) {
        #[cfg(target_os="android")] unsafe {
            if !self.display.is_null() {
                eglMakeCurrent(self.display,EGL_NO_SURFACE,EGL_NO_SURFACE,EGL_NO_CONTEXT);
                if !self.context.is_null(){ eglDestroyContext(self.display,self.context); }
                if !self.surface.is_null(){ eglDestroySurface(self.display,self.surface); }
                eglTerminate(self.display);
            }
        }
    }
}

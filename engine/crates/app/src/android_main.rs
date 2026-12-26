//! NativeActivity entry: window, EGL via GlesRenderer, touch into ViewportSurface, FPS log.

#![allow(clippy::all, non_snake_case, non_camel_case_types)]

use engine_core::Vec3;
use engine_editor::Editor;
use engine_platform::motion_to_touch;
use engine_render::{Camera, GlesRenderer, Renderer};
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_void};
use std::ptr::null_mut;
use std::sync::{Condvar, Mutex};
use std::time::Instant;

const RTLD_NOW: c_int = 2;
const ALOOPER_PREPARE_ALLOW_NON_CALLBACKS: c_int = 1;
const AINPUT_EVENT_TYPE_MOTION: i32 = 2;

extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

#[repr(C)]
struct ANativeActivityCallbacks {
    onStart: Option<extern "C" fn(*mut ANativeActivity)>,
    onResume: Option<extern "C" fn(*mut ANativeActivity)>,
    onSaveInstanceState: Option<extern "C" fn(*mut ANativeActivity, *mut usize) -> *mut c_void>,
    onPause: Option<extern "C" fn(*mut ANativeActivity)>,
    onStop: Option<extern "C" fn(*mut ANativeActivity)>,
    onDestroy: Option<extern "C" fn(*mut ANativeActivity)>,
    onWindowFocusChanged: Option<extern "C" fn(*mut ANativeActivity, c_int)>,
    onNativeWindowCreated: Option<extern "C" fn(*mut ANativeActivity, *mut c_void)>,
    onNativeWindowResized: Option<extern "C" fn(*mut ANativeActivity, *mut c_void)>,
    onNativeWindowRedrawNeeded: Option<extern "C" fn(*mut ANativeActivity, *mut c_void)>,
    onNativeWindowDestroyed: Option<extern "C" fn(*mut ANativeActivity, *mut c_void)>,
    onInputQueueCreated: Option<extern "C" fn(*mut ANativeActivity, *mut c_void)>,
    onInputQueueDestroyed: Option<extern "C" fn(*mut ANativeActivity, *mut c_void)>,
    onContentRectChanged: Option<extern "C" fn(*mut ANativeActivity, *const c_int)>,
    onConfigurationChanged: Option<extern "C" fn(*mut ANativeActivity)>,
    onLowMemory: Option<extern "C" fn(*mut ANativeActivity)>,
}

#[repr(C)]
struct ANativeActivity {
    callbacks: *mut ANativeActivityCallbacks,
    vm: *mut c_void,
    env: *mut c_void,
    clazz: *mut c_void,
    internalDataPath: *const c_char,
    externalDataPath: *const c_char,
    sdkVersion: i32,
    instance: *mut c_void,
    assetManager: *mut c_void,
    obbPath: *const c_char,
}

struct App {
    window: usize,
    queue: usize,
    looper: usize,
    width: u32,
    height: u32,
    alive: bool,
    focused: bool,
    dropped: bool,
    data_path: String,
}

struct Shared {
    app: Mutex<App>,
    cv: Condvar,
}

fn shared() -> &'static Shared {
    use std::sync::OnceLock;
    static S: OnceLock<Shared> = OnceLock::new();
    S.get_or_init(|| Shared {
        app: Mutex::new(App {
            window: 0,
            queue: 0,
            looper: 0,
            width: 0,
            height: 0,
            alive: false,
            focused: false,
            dropped: true,
            data_path: String::new(),
        }),
        cv: Condvar::new(),
    })
}

fn logi(msg: &str) {
    unsafe {
        let lib = dlopen(b"liblog.so\0".as_ptr().cast(), RTLD_NOW);
        if lib.is_null() {
            return;
        }
        let sym = dlsym(lib, b"__android_log_print\0".as_ptr().cast());
        if sym.is_null() {
            return;
        }
        let f: extern "C" fn(c_int, *const c_char, *const c_char, ...) -> c_int = std::mem::transmute(sym);
        let tag = b"Forplit\0";
        let fmt = b"%s\0";
        let text = CString::new(msg.replace('%', "%%")).unwrap_or_else(|_| CString::new("log").unwrap());
        f(4, tag.as_ptr().cast(), fmt.as_ptr().cast(), text.as_ptr());
    }
}

fn load_sym<T>(lib: *mut c_void, name: &str) -> Option<T> {
    let c = CString::new(name).ok()?;
    let p = unsafe { dlsym(lib, c.as_ptr()) };
    if p.is_null() {
        None
    } else {
        Some(unsafe { std::mem::transmute_copy(&p) })
    }
}

extern "C" fn on_start(_: *mut ANativeActivity) {}
extern "C" fn on_resume(_: *mut ANativeActivity) {}
extern "C" fn on_pause(_: *mut ANativeActivity) {}
extern "C" fn on_stop(_: *mut ANativeActivity) {}
extern "C" fn on_focus(_: *mut ANativeActivity, has: c_int) {
    let mut g = shared().app.lock().unwrap();
    g.focused = has != 0;
}
extern "C" fn on_window(activity: *mut ANativeActivity, window: *mut c_void) {
    let _ = activity;
    let (w, h) = window_size(window);
    let mut g = shared().app.lock().unwrap();
    g.window = window as usize;
    g.width = w;
    g.height = h;
    g.alive = true;
    // The previous thread ends with its window, so each new window gets one.
    if g.dropped {
        g.dropped = false;
        std::thread::spawn(render_thread);
    }
    shared().cv.notify_all();
    logi(&format!("window {w}x{h}"));
}
extern "C" fn on_window_resized(_: *mut ANativeActivity, window: *mut c_void) {
    let (w, h) = window_size(window);
    let mut g = shared().app.lock().unwrap();
    g.width = w;
    g.height = h;
}
extern "C" fn on_window_destroyed(_: *mut ANativeActivity, _: *mut c_void) {
    let s = shared();
    let mut g = s.app.lock().unwrap();
    g.window = 0;
    g.alive = false;
    s.cv.notify_all();
    let looper = g.looper;
    drop(g);
    wake_looper(looper);
    let mut g = s.app.lock().unwrap();
    while !g.dropped {
        g = s.cv.wait(g).unwrap();
    }
}
extern "C" fn on_queue(_: *mut ANativeActivity, queue: *mut c_void) {
    let mut g = shared().app.lock().unwrap();
    g.queue = queue as usize;
    shared().cv.notify_all();
}
extern "C" fn on_queue_destroyed(_: *mut ANativeActivity, _: *mut c_void) {
    let mut g = shared().app.lock().unwrap();
    g.queue = 0;
}
extern "C" fn on_destroy(_: *mut ANativeActivity) {
    let s = shared();
    let mut g = s.app.lock().unwrap();
    g.alive = false;
    g.window = 0;
    s.cv.notify_all();
    let looper = g.looper;
    drop(g);
    wake_looper(looper);
}
extern "C" fn on_redraw(_: *mut ANativeActivity, _: *mut c_void) {}
extern "C" fn on_content(_: *mut ANativeActivity, _: *const c_int) {}
extern "C" fn on_config(_: *mut ANativeActivity) {}
extern "C" fn on_lowmem(_: *mut ANativeActivity) {}

fn window_size(window: *mut c_void) -> (u32, u32) {
    unsafe {
        let lib = dlopen(b"libandroid.so\0".as_ptr().cast(), RTLD_NOW);
        if lib.is_null() || window.is_null() {
            return (1280, 720);
        }
        type GetFn = unsafe extern "C" fn(*mut c_void) -> i32;
        let gw: GetFn = match load_sym(lib, "ANativeWindow_getWidth") {
            Some(f) => f,
            None => return (1280, 720),
        };
        let gh: GetFn = match load_sym(lib, "ANativeWindow_getHeight") {
            Some(f) => f,
            None => return (1280, 720),
        };
        (gw(window).max(1) as u32, gh(window).max(1) as u32)
    }
}

fn wake_looper(looper: usize) {
    if looper == 0 {
        return;
    }
    unsafe {
        let lib = dlopen(b"libandroid.so\0".as_ptr().cast(), RTLD_NOW);
        if lib.is_null() {
            return;
        }
        type Wake = unsafe extern "C" fn(*mut c_void);
        if let Some(f) = load_sym::<Wake>(lib, "ALooper_wake") {
            f(looper as *mut c_void);
        }
    }
}

const STUDIO: &str = include_str!("../../../examples/scenes/studio.scene");

fn pump_input(android: *mut c_void, queue: *mut c_void, editor: &mut Editor) {
    if queue.is_null() {
        return;
    }
    unsafe {
        type GetEvent = unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32;
        type Pre = unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32;
        type Finish = unsafe extern "C" fn(*mut c_void, *mut c_void, i32);
        type EvType = unsafe extern "C" fn(*const c_void) -> i32;
        type Action = unsafe extern "C" fn(*const c_void) -> i32;
        type PtrCount = unsafe extern "C" fn(*const c_void) -> usize;
        type PtrId = unsafe extern "C" fn(*const c_void, usize) -> i32;
        type PtrXY = unsafe extern "C" fn(*const c_void, usize) -> f32;
        let get_event: GetEvent = match load_sym(android, "AInputQueue_getEvent") {
            Some(f) => f,
            None => return,
        };
        let pre: Pre = match load_sym(android, "AInputQueue_preDispatchEvent") {
            Some(f) => f,
            None => return,
        };
        let finish: Finish = match load_sym(android, "AInputQueue_finishEvent") {
            Some(f) => f,
            None => return,
        };
        let ev_type: EvType = match load_sym(android, "AInputEvent_getType") {
            Some(f) => f,
            None => return,
        };
        let action: Action = match load_sym(android, "AMotionEvent_getAction") {
            Some(f) => f,
            None => return,
        };
        let count: PtrCount = match load_sym(android, "AMotionEvent_getPointerCount") {
            Some(f) => f,
            None => return,
        };
        let pid: PtrId = match load_sym(android, "AMotionEvent_getPointerId") {
            Some(f) => f,
            None => return,
        };
        let px: PtrXY = match load_sym(android, "AMotionEvent_getX") {
            Some(f) => f,
            None => return,
        };
        let py: PtrXY = match load_sym(android, "AMotionEvent_getY") {
            Some(f) => f,
            None => return,
        };
        loop {
            let mut event = null_mut();
            if get_event(queue, &mut event) < 0 {
                break;
            }
            if pre(queue, event) != 0 {
                continue;
            }
            if ev_type(event) == AINPUT_EVENT_TYPE_MOTION {
                let act = action(event);
                let n = count(event).max(1);
                // A move event carries every finger; other events name one.
                let index = ((act >> 8) & 0xff) as usize;
                let pointers = if act & 0xff == 2 { 0..n } else if index < n { index..index + 1 } else { 0..1 };
                for i in pointers {
                    if let Some(ev) = motion_to_touch(act, pid(event, i) as u64, px(event, i), py(event, i)) {
                        editor.touch(ev);
                    }
                }
            }
            finish(queue, event, 1);
        }
    }
}

fn attach_queue(android: *mut c_void, queue: *mut c_void, looper: *mut c_void) {
    if queue.is_null() || looper.is_null() {
        return;
    }
    unsafe {
        type Attach = unsafe extern "C" fn(*mut c_void, *mut c_void, i32, *mut c_void, *mut c_void);
        if let Some(f) = load_sym::<Attach>(android, "AInputQueue_attachLooper") {
            f(queue, looper, 1, null_mut(), null_mut());
        }
    }
}

fn render_thread() {
    let android = unsafe { dlopen(b"libandroid.so\0".as_ptr().cast(), RTLD_NOW) };
    if android.is_null() {
        logi("libandroid missing");
        return;
    }
    type Prepare = unsafe extern "C" fn(c_int) -> *mut c_void;
    type Poll = unsafe extern "C" fn(c_int, *mut c_int, *mut c_int, *mut *mut c_void) -> c_int;
    let prepare: Prepare = match load_sym(android, "ALooper_prepare") {
        Some(f) => f,
        None => {
            logi("ALooper_prepare missing");
            return;
        }
    };
    let poll: Poll = match load_sym(android, "ALooper_pollAll") {
        Some(f) => f,
        None => {
            logi("ALooper_pollAll missing");
            return;
        }
    };
    let looper = unsafe { prepare(ALOOPER_PREPARE_ALLOW_NON_CALLBACKS) };
    {
        let mut g = shared().app.lock().unwrap();
        g.looper = looper as usize;
    }

    let (window, w, h) = {
        let s = shared();
        let mut g = s.app.lock().unwrap();
        while g.alive && g.window == 0 {
            g = s.cv.wait(g).unwrap();
        }
        (g.window as *mut c_void, g.width.max(1), g.height.max(1))
    };
    if window.is_null() {
        mark_dropped();
        return;
    }

    let mut renderer = match GlesRenderer::with_window(window, w, h) {
        Ok(r) => r,
        Err(e) => {
            logi(&format!("egl failed: {e}"));
            mark_dropped();
            return;
        }
    };
    let mut editor = match Editor::open(STUDIO, None) {
        Ok(e) => e,
        Err(e) => {
            logi(&format!("studio.scene failed: {e}"));
            mark_dropped();
            return;
        }
    };
    editor.set_viewport(w as f32, h as f32);
    // Start where the scene's own camera stands: (0, 1.6, 4) looking slightly down.
    editor.camera.target = Vec3::new(0.0, 0.45, 0.0);
    editor.camera.pitch = 0.28;
    editor.camera.distance = 4.16;
    let mut scene = renderer.upload_editable_scene(&editor.scene);
    let mut frames: u32 = 0;
    let mut stamp = Instant::now();
    let mut attached = 0usize;
    logi("render loop start");

    loop {
        let (alive, queue, path) = {
            let g = shared().app.lock().unwrap();
            (g.alive && g.window != 0, g.queue, g.data_path.clone())
        };
        if !alive {
            break;
        }
        if queue != 0 && attached != queue {
            attach_queue(android, queue as *mut c_void, looper);
            attached = queue;
        }
        let _ = unsafe { poll(8, null_mut(), null_mut(), null_mut()) };
        if queue != 0 {
            pump_input(android, queue as *mut c_void, &mut editor);
            renderer.sync_editable_scene(&editor.scene, &mut scene, editor.selected);
            renderer.overlay = editor.toolbar();
        }
        let position = editor.camera.position();
        let camera = Camera {
            position,
            forward: (editor.camera.target - position).normalized(),
            fov_y_radians: engine_editor::FOV_Y,
            near: 0.1,
            far: 100.0,
        };
        let t0 = Instant::now();
        if let Err(e) = (|| {
            renderer.begin_frame(&camera)?;
            renderer.submit_scene(&scene)?;
            renderer.end_frame()?;
            Ok::<(), engine_render::GlesError>(())
        })() {
            logi(&format!("frame error: {e}"));
            break;
        }
        frames += 1;
        let elapsed = stamp.elapsed().as_secs_f32();
        if elapsed >= 1.0 {
            let fps = frames as f32 / elapsed;
            let ms = t0.elapsed().as_secs_f32() * 1000.0;
            let line = format!("fps {fps:.1} frame {ms:.2} ms");
            logi(&line);
            if !path.is_empty() {
                let _ = std::fs::write(format!("{path}/fps.txt"), &line);
            }
            frames = 0;
            stamp = Instant::now();
        }
    }
    drop(renderer);
    mark_dropped();
    logi("render loop stop");
}

fn mark_dropped() {
    let s = shared();
    let mut g = s.app.lock().unwrap();
    g.dropped = true;
    s.cv.notify_all();
}

#[no_mangle]
pub unsafe extern "C" fn ANativeActivity_onCreate(activity: *mut ANativeActivity, _: *mut c_void, _: usize) {
    logi("ANativeActivity_onCreate");
    // Android owns this struct and calls through its own copy of the address,
    // so fill it in place: replacing the pointer means no callback ever runs.
    *(*activity).callbacks = ANativeActivityCallbacks {
        onStart: Some(on_start),
        onResume: Some(on_resume),
        onSaveInstanceState: None,
        onPause: Some(on_pause),
        onStop: Some(on_stop),
        onDestroy: Some(on_destroy),
        onWindowFocusChanged: Some(on_focus),
        onNativeWindowCreated: Some(on_window),
        onNativeWindowResized: Some(on_window_resized),
        onNativeWindowRedrawNeeded: Some(on_redraw),
        onNativeWindowDestroyed: Some(on_window_destroyed),
        onInputQueueCreated: Some(on_queue),
        onInputQueueDestroyed: Some(on_queue_destroyed),
        onContentRectChanged: Some(on_content),
        onConfigurationChanged: Some(on_config),
        onLowMemory: Some(on_lowmem),
    };
    let path = if (*activity).internalDataPath.is_null() {
        String::new()
    } else {
        CStr::from_ptr((*activity).internalDataPath).to_string_lossy().into_owned()
    };
    {
        let mut g = shared().app.lock().unwrap();
        g.alive = true;
        g.dropped = true;
        g.data_path = path;
        g.window = 0;
        g.queue = 0;
    }
}

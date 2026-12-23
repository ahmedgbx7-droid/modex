//! EGL and GLES 3.0 entry points, loaded at run time (Android and Linux).

use std::ffi::{c_char, c_void, CString};

pub struct Library(*mut c_void);

#[cfg(any(target_os = "android", target_os = "linux"))]
#[link(name = "dl")]
extern "C" {
    fn dlopen(name: *const c_char, flags: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

impl Library {
    /// Open the first of `names` that loads.
    pub fn open(names: &[&str]) -> Result<Self, String> {
        #[cfg(any(target_os = "android", target_os = "linux"))]
        for name in names {
            let name = CString::new(*name).map_err(|e| e.to_string())?;
            let handle = unsafe { dlopen(name.as_ptr(), 2) };
            if !handle.is_null() {
                return Ok(Self(handle));
            }
        }
        Err(format!("cannot load any of {names:?}"))
    }

    fn symbol(&self, name: &str) -> Result<*mut c_void, String> {
        let c = CString::new(name).map_err(|e| e.to_string())?;
        #[cfg(any(target_os = "android", target_os = "linux"))]
        {
            let p = unsafe { dlsym(self.0, c.as_ptr()) };
            if !p.is_null() {
                return Ok(p);
            }
        }
        let _ = (self.0, c);
        Err(format!("missing symbol {name}"))
    }
}

macro_rules! api {
    ($name:ident { $($f:ident = $sym:literal ($($a:ty),*) $(-> $r:ty)?;)* }) => {
        pub struct $name { $(pub $f: unsafe extern "C" fn($($a),*) $(-> $r)?,)* }
        impl $name {
            pub fn load(lib: &Library) -> Result<Self, String> {
                // Each pointer is transmuted to the C signature of that symbol.
                unsafe {
                    Ok(Self { $($f: std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($a),*) $(-> $r)?>(lib.symbol($sym)?),)* })
                }
            }
        }
    };
}

pub type P = *mut c_void;

api!(Egl {
    get_display = "eglGetDisplay"(P) -> P;
    initialize = "eglInitialize"(P, *mut i32, *mut i32) -> u32;
    choose_config = "eglChooseConfig"(P, *const i32, *mut P, i32, *mut i32) -> u32;
    window_surface = "eglCreateWindowSurface"(P, P, P, *const i32) -> P;
    pbuffer_surface = "eglCreatePbufferSurface"(P, P, *const i32) -> P;
    create_context = "eglCreateContext"(P, P, P, *const i32) -> P;
    make_current = "eglMakeCurrent"(P, P, P, P) -> u32;
    swap_buffers = "eglSwapBuffers"(P, P) -> u32;
    destroy_surface = "eglDestroySurface"(P, P) -> u32;
    destroy_context = "eglDestroyContext"(P, P) -> u32;
});

api!(Gl {
    enable = "glEnable"(u32);
    viewport = "glViewport"(i32, i32, i32, i32);
    clear_color = "glClearColor"(f32, f32, f32, f32);
    clear = "glClear"(u32);
    get_integer = "glGetIntegerv"(u32, *mut i32);
    get_error = "glGetError"() -> u32;
    create_shader = "glCreateShader"(u32) -> u32;
    shader_source = "glShaderSource"(u32, i32, *const *const c_char, *const i32);
    compile_shader = "glCompileShader"(u32);
    get_shader = "glGetShaderiv"(u32, u32, *mut i32);
    shader_log = "glGetShaderInfoLog"(u32, i32, *mut i32, *mut c_char);
    create_program = "glCreateProgram"() -> u32;
    attach_shader = "glAttachShader"(u32, u32);
    link_program = "glLinkProgram"(u32);
    get_program = "glGetProgramiv"(u32, u32, *mut i32);
    use_program = "glUseProgram"(u32);
    uniform_location = "glGetUniformLocation"(u32, *const c_char) -> i32;
    uniform_1i = "glUniform1i"(i32, i32);
    uniform_2f = "glUniform2f"(i32, f32, f32);
    uniform_3f = "glUniform3f"(i32, f32, f32, f32);
    uniform_4f = "glUniform4f"(i32, f32, f32, f32, f32);
    uniform_matrix = "glUniformMatrix4fv"(i32, i32, u8, *const f32);
    gen_vertex_arrays = "glGenVertexArrays"(i32, *mut u32);
    bind_vertex_array = "glBindVertexArray"(u32);
    delete_vertex_arrays = "glDeleteVertexArrays"(i32, *const u32);
    gen_buffers = "glGenBuffers"(i32, *mut u32);
    bind_buffer = "glBindBuffer"(u32, u32);
    buffer_data = "glBufferData"(u32, isize, *const c_void, u32);
    delete_buffers = "glDeleteBuffers"(i32, *const u32);
    enable_attribute = "glEnableVertexAttribArray"(u32);
    attribute_pointer = "glVertexAttribPointer"(u32, i32, u32, u8, i32, *const c_void);
    draw_elements = "glDrawElements"(u32, i32, u32, *const c_void);
    gen_textures = "glGenTextures"(i32, *mut u32);
    active_texture = "glActiveTexture"(u32);
    bind_texture = "glBindTexture"(u32, u32);
    tex_image = "glTexImage2D"(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
    tex_storage = "glTexStorage2D"(u32, i32, u32, i32, i32);
    tex_parameter = "glTexParameteri"(u32, u32, i32);
    generate_mipmap = "glGenerateMipmap"(u32);
    delete_textures = "glDeleteTextures"(i32, *const u32);
    gen_framebuffers = "glGenFramebuffers"(i32, *mut u32);
    bind_framebuffer = "glBindFramebuffer"(u32, u32);
    framebuffer_texture = "glFramebufferTexture2D"(u32, u32, u32, u32, i32);
    framebuffer_renderbuffer = "glFramebufferRenderbuffer"(u32, u32, u32, u32);
    framebuffer_status = "glCheckFramebufferStatus"(u32) -> u32;
    gen_renderbuffers = "glGenRenderbuffers"(i32, *mut u32);
    bind_renderbuffer = "glBindRenderbuffer"(u32, u32);
    storage_multisample = "glRenderbufferStorageMultisample"(u32, i32, u32, i32, i32);
    blit = "glBlitFramebuffer"(i32, i32, i32, i32, i32, i32, i32, i32, u32, u32);
    read_pixels = "glReadPixels"(i32, i32, i32, i32, u32, u32, *mut c_void);
});

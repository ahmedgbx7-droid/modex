//! Forward renderer: one shadow pass, then lit, textured, multisampled colour.

use crate::egl::{EglContext, EglError};
use crate::gl::{Gl, Library};
use crate::material::{AmbientLight, DirectionalLight, Material};
use crate::math::{Frustum, Mat4};
use crate::mesh::{Mesh, Vertex};
use crate::texture::Texture;
use crate::{Camera, Renderer};
use engine_core::{Scene, Transform, Vec3};
use std::collections::HashMap;
use std::ffi::CString;
use std::ptr::{null, null_mut};

#[derive(Debug)]
pub enum GlesError {
    Egl(EglError),
    Shader(String),
    Gl(String),
    BufferTooSmall,
}

impl std::fmt::Display for GlesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for GlesError {}
impl From<EglError> for GlesError {
    fn from(e: EglError) -> Self {
        Self::Egl(e)
    }
}

const SHADOW_SIZE: i32 = 1024;

const DEPTH_VS: &str = "#version 300 es
layout(location=0) in vec3 position;
uniform mat4 u_mvp;
void main(){ gl_Position = u_mvp * vec4(position, 1.0); }";
const DEPTH_FS: &str = "#version 300 es
precision mediump float;
void main(){}";

const VS: &str = "#version 300 es
layout(location=0) in vec3 position;
layout(location=1) in vec3 normal;
layout(location=2) in vec2 uv;
uniform mat4 u_mvp, u_model, u_normal, u_shadow;
out vec3 v_world, v_normal;
out vec4 v_shadow;
out vec2 v_uv;
void main(){
  vec4 world = u_model * vec4(position, 1.0);
  v_world = world.xyz;
  v_normal = mat3(u_normal) * normal;
  v_shadow = u_shadow * world;
  v_uv = uv;
  gl_Position = u_mvp * vec4(position, 1.0);
}";
const FS: &str = "#version 300 es
precision highp float;
in vec3 v_world, v_normal;
in vec4 v_shadow;
in vec2 v_uv;
uniform sampler2D u_texture;
uniform highp sampler2DShadow u_depth;
uniform vec4 u_albedo;
uniform vec2 u_surface; // metallic, roughness
uniform vec3 u_eye, u_to_light, u_light, u_ambient;
out vec4 colour;
void main(){
  vec4 tex = texture(u_texture, v_uv);
  vec3 base = pow(tex.rgb, vec3(2.2)) * u_albedo.rgb;
  vec3 n = normalize(v_normal);
  vec3 view = normalize(u_eye - v_world);
  float diffuse = max(dot(n, u_to_light), 0.0);
  vec3 s = v_shadow.xyz / v_shadow.w * 0.5 + 0.5;
  float lit = 1.0;
  if (s.z < 1.0 && s.x > 0.0 && s.x < 1.0 && s.y > 0.0 && s.y < 1.0) {
    float bias = 0.0015 + 0.004 * (1.0 - diffuse);
    vec2 texel = 1.0 / vec2(textureSize(u_depth, 0));
    lit = 0.0;
    for (int x = -1; x <= 1; x++) for (int y = -1; y <= 1; y++)
      lit += texture(u_depth, vec3(s.xy + vec2(x, y) * texel, s.z - bias));
    lit /= 9.0;
  }
  float rough = clamp(u_surface.y, 0.05, 1.0);
  float shine = pow(max(dot(n, normalize(u_to_light + view)), 0.0), mix(160.0, 8.0, rough));
  vec3 specular = mix(vec3(0.04), base, u_surface.x) * shine * (1.5 - rough);
  vec3 c = base * u_ambient + (base * (1.0 - 0.85 * u_surface.x) * diffuse + specular * step(0.0, diffuse)) * u_light * lit;
  // Cheap sky reflection so that metals do not look black.
  vec3 r = reflect(-view, n);
  c = c * mix(vec3(1.0), u_albedo.rgb, u_surface.x) + base * u_surface.x * mix(vec3(0.18, 0.12, 0.07), vec3(0.85, 0.78, 0.66), smoothstep(-0.4, 0.7, r.y));
  colour = vec4(pow(c / (1.0 + c * 0.5), vec3(1.0 / 2.2)), 1.0);
}";

struct GpuMesh {
    vao: u32,
    buffers: [u32; 2],
    count: i32,
    radius: f32,
}

pub struct GlesRenderer {
    pub egl: EglContext,
    gl: Gl,
    lit: u32,
    depth: u32,
    /// Multisampled target, its single-sample copy and the shadow map.
    msaa: u32,
    resolve: u32,
    shadow: u32,
    shadow_texture: u32,
    white: u32,
    meshes: HashMap<u32, GpuMesh>,
    materials: HashMap<u32, Material>,
    textures: HashMap<u32, u32>,
    draws: Vec<(u32, u32, Transform)>,
    camera: Camera,
    pixels: Vec<u8>,
    pub light: DirectionalLight,
    pub ambient: AmbientLight,
    pub background: Vec3,
    pub frames: u64,
    pub drawn: u32,
    pub culled: u32,
}

fn program(gl: &Gl, vs: &str, fs: &str) -> Result<u32, GlesError> {
    unsafe {
        let p = (gl.create_program)();
        for (kind, source) in [(0x8B31, vs), (0x8B30, fs)] {
            let s = (gl.create_shader)(kind);
            let c = CString::new(source).map_err(|e| GlesError::Shader(e.to_string()))?;
            (gl.shader_source)(s, 1, &c.as_ptr(), null());
            (gl.compile_shader)(s);
            let mut ok = 0;
            (gl.get_shader)(s, 0x8B81, &mut ok);
            if ok == 0 {
                let mut log = [0u8; 1024];
                let mut len = 0;
                (gl.shader_log)(s, 1024, &mut len, log.as_mut_ptr().cast());
                return Err(GlesError::Shader(String::from_utf8_lossy(&log[..len.max(0) as usize]).into_owned()));
            }
            (gl.attach_shader)(p, s);
        }
        (gl.link_program)(p);
        let mut ok = 0;
        (gl.get_program)(p, 0x8B82, &mut ok);
        if ok == 0 { Err(GlesError::Shader("program link failed".into())) } else { Ok(p) }
    }
}

fn texture_2d(gl: &Gl, width: u32, height: u32, rgba: &[u8]) -> u32 {
    let mut id = 0;
    unsafe {
        (gl.gen_textures)(1, &mut id);
        (gl.active_texture)(0x84C0);
        (gl.bind_texture)(0x0DE1, id);
        (gl.tex_image)(0x0DE1, 0, 0x8058, width as i32, height as i32, 0, 0x1908, 0x1401, rgba.as_ptr().cast());
        // Tiny textures are colour atlases: keep their cells sharp.
        let (min, mag) = if height < 4 { (0x2600, 0x2600) } else { (0x2703, 0x2601) };
        (gl.generate_mipmap)(0x0DE1);
        (gl.tex_parameter)(0x0DE1, 0x2801, min);
        (gl.tex_parameter)(0x0DE1, 0x2800, mag);
    }
    id
}

/// Framebuffer with colour and depth renderbuffers.
fn target(gl: &Gl, width: i32, height: i32, samples: i32) -> Result<u32, GlesError> {
    let mut fbo = 0;
    unsafe {
        (gl.gen_framebuffers)(1, &mut fbo);
        (gl.bind_framebuffer)(0x8D40, fbo);
        for (format, attachment) in [(0x8058, 0x8CE0), (0x81A6, 0x8D00)] {
            let mut rb = 0;
            (gl.gen_renderbuffers)(1, &mut rb);
            (gl.bind_renderbuffer)(0x8D41, rb);
            (gl.storage_multisample)(0x8D41, samples, format, width, height);
            (gl.framebuffer_renderbuffer)(0x8D40, attachment, 0x8D41, rb);
        }
        if (gl.framebuffer_status)(0x8D40) != 0x8CD5 {
            return Err(GlesError::Gl("incomplete colour framebuffer".into()));
        }
    }
    Ok(fbo)
}

/// Orthographic light camera around a sphere, looking along `direction`.
fn light_matrix(direction: Vec3, centre: Vec3, radius: f32) -> Mat4 {
    let d = direction.normalized();
    let up = if d.y.abs() > 0.99 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
    let view = Mat4::look_at(centre - d * (radius * 2.0), centre, up);
    let mut ortho = Mat4::IDENTITY;
    ortho.m[0] = 1.0 / radius;
    ortho.m[5] = 1.0 / radius;
    ortho.m[10] = -2.0 / (radius * 3.0);
    ortho.m[14] = -(radius * 4.0) / (radius * 3.0);
    ortho.mul(view)
}

impl GlesRenderer {
    pub fn with_window(native: *mut std::ffi::c_void, w: u32, h: u32) -> Result<Self, GlesError> {
        Self::from_egl(EglContext::new_window(native, w, h)?)
    }

    pub fn with_pbuffer(w: u32, h: u32) -> Result<Self, GlesError> {
        Self::from_egl(EglContext::new_pbuffer(w, h)?)
    }

    fn from_egl(egl: EglContext) -> Result<Self, GlesError> {
        let lib = Library::open(&["libGLESv3.so", "libGLESv2.so.2", "libGLESv2.so"]).map_err(GlesError::Gl)?;
        let gl = Gl::load(&lib).map_err(GlesError::Gl)?;
        let lit = program(&gl, VS, FS)?;
        let depth = program(&gl, DEPTH_VS, DEPTH_FS)?;
        let (w, h) = (egl.width.max(1) as i32, egl.height.max(1) as i32);
        let mut samples = 0;
        unsafe { (gl.get_integer)(0x8D57, &mut samples) };
        let msaa = target(&gl, w, h, samples.clamp(0, 4))?;
        let resolve = target(&gl, w, h, 0)?;
        let (mut shadow, mut shadow_texture) = (0, 0);
        unsafe {
            (gl.gen_textures)(1, &mut shadow_texture);
            (gl.bind_texture)(0x0DE1, shadow_texture);
            (gl.tex_storage)(0x0DE1, 1, 0x81A6, SHADOW_SIZE, SHADOW_SIZE);
            // Linear depth comparison, clamped at the edges.
            for (name, value) in [(0x2801, 0x2601), (0x2800, 0x2601), (0x2802, 0x812F), (0x2803, 0x812F), (0x884C, 0x884E)] {
                (gl.tex_parameter)(0x0DE1, name, value);
            }
            (gl.gen_framebuffers)(1, &mut shadow);
            (gl.bind_framebuffer)(0x8D40, shadow);
            (gl.framebuffer_texture)(0x8D40, 0x8D00, 0x0DE1, shadow_texture, 0);
            if (gl.framebuffer_status)(0x8D40) != 0x8CD5 {
                return Err(GlesError::Gl("incomplete shadow framebuffer".into()));
            }
        }
        let white = texture_2d(&gl, 1, 1, &[255; 4]);
        let mut r = Self {
            egl, gl, lit, depth, msaa, resolve, shadow, shadow_texture, white,
            meshes: HashMap::new(),
            materials: HashMap::new(),
            textures: HashMap::new(),
            draws: Vec::new(),
            camera: Camera::default(),
            pixels: Vec::new(),
            light: DirectionalLight::default(),
            ambient: AmbientLight::default(),
            background: Vec3::new(0.55, 0.68, 0.85),
            frames: 0,
            drawn: 0,
            culled: 0,
        };
        r.set_mesh(0, Mesh::unit_cube());
        r.set_material(0, Material::default());
        Ok(r)
    }

    pub fn set_mesh(&mut self, id: u32, mut mesh: Mesh) {
        mesh.recompute_radius();
        let gl = &self.gl;
        let (mut vao, mut buffers) = (0, [0; 2]);
        let stride = std::mem::size_of::<Vertex>() as i32;
        unsafe {
            (gl.gen_vertex_arrays)(1, &mut vao);
            (gl.bind_vertex_array)(vao);
            (gl.gen_buffers)(2, buffers.as_mut_ptr());
            (gl.bind_buffer)(0x8892, buffers[0]);
            (gl.buffer_data)(0x8892, std::mem::size_of_val(&mesh.vertices[..]) as isize, mesh.vertices.as_ptr().cast(), 0x88E4);
            (gl.bind_buffer)(0x8893, buffers[1]);
            (gl.buffer_data)(0x8893, std::mem::size_of_val(&mesh.indices[..]) as isize, mesh.indices.as_ptr().cast(), 0x88E4);
            for (index, size, offset) in [(0, 3, 0usize), (1, 3, 12), (2, 2, 24)] {
                (gl.enable_attribute)(index);
                (gl.attribute_pointer)(index, size, 0x1406, 0, stride, offset as *const _);
            }
            (gl.bind_vertex_array)(0);
        }
        let new = GpuMesh { vao, buffers, count: mesh.indices.len() as i32, radius: mesh.radius };
        if let Some(old) = self.meshes.insert(id, new) {
            unsafe {
                (gl.delete_vertex_arrays)(1, &old.vao);
                (gl.delete_buffers)(2, old.buffers.as_ptr());
            }
        }
    }

    pub fn set_material(&mut self, id: u32, m: Material) {
        self.materials.insert(id, m);
    }

    pub fn set_texture(&mut self, id: u32, t: Texture) {
        assert_eq!(t.rgba.len(), (t.width * t.height * 4) as usize, "texture size");
        let new = texture_2d(&self.gl, t.width, t.height, &t.rgba);
        if let Some(old) = self.textures.insert(id, new) {
            unsafe { (self.gl.delete_textures)(1, &old) };
        }
    }

    pub fn set_light(&mut self, l: DirectionalLight) {
        self.light = l;
    }

    pub fn set_ambient(&mut self, a: AmbientLight) {
        self.ambient = a;
    }

    fn uniform(&self, program: u32, name: &'static str) -> i32 {
        let mut c = [0u8; 16];
        c[..name.len()].copy_from_slice(name.as_bytes());
        unsafe { (self.gl.uniform_location)(program, c.as_ptr().cast()) }
    }

    fn draw(&self) -> Result<(), GlesError> {
        let gl = &self.gl;
        let (w, h) = (self.egl.width.max(1) as i32, self.egl.height.max(1) as i32);
        let models: Vec<(&GpuMesh, u32, Mat4, Transform)> = self
            .draws
            .iter()
            .filter_map(|&(mesh, material, t)| {
                let model = Mat4::translation(t.position).mul(Mat4::from_quat(t.rotation)).mul(Mat4::scale(t.scale));
                Some((self.meshes.get(&mesh)?, material, model, t))
            })
            .collect();
        // Fit the shadow map around everything except very large ground pieces.
        let small: Vec<(Vec3, f32)> = models
            .iter()
            .map(|(m, _, _, t)| (t.position, m.radius * t.scale.x.max(t.scale.y).max(t.scale.z)))
            .filter(|&(_, r)| r < 5.0)
            .collect();
        let centre = small.iter().fold(Vec3::ZERO, |a, &(p, _)| a + p) * (1.0 / small.len().max(1) as f32);
        let radius = small.iter().fold(2.0_f32, |a, &(p, r)| a.max((p - centre).length() + r));
        let shadow_matrix = light_matrix(self.light.direction, centre, radius);
        let camera = self.camera;
        let view_proj = Mat4::perspective(camera.fov_y_radians, w as f32 / h as f32, camera.near, camera.far)
            .mul(Mat4::look_at(camera.position, camera.position + camera.forward, Vec3::new(0.0, 1.0, 0.0)));
        let frustum = Frustum::from_view_proj(view_proj);
        unsafe {
            (gl.enable)(0x0B71);
            (gl.bind_framebuffer)(0x8D40, self.shadow);
            (gl.viewport)(0, 0, SHADOW_SIZE, SHADOW_SIZE);
            (gl.clear)(0x100);
            (gl.use_program)(self.depth);
            let mvp = self.uniform(self.depth, "u_mvp");
            for (mesh, _, model, _) in &models {
                (gl.uniform_matrix)(mvp, 1, 0, shadow_matrix.mul(*model).m.as_ptr());
                (gl.bind_vertex_array)(mesh.vao);
                (gl.draw_elements)(4, mesh.count, 0x1405, null());
            }

            (gl.bind_framebuffer)(0x8D40, self.msaa);
            (gl.viewport)(0, 0, w, h);
            let bg = self.background;
            (gl.clear_color)(bg.x, bg.y, bg.z, 1.0);
            (gl.clear)(0x4100);
            let p = self.lit;
            (gl.use_program)(p);
            (gl.uniform_1i)(self.uniform(p, "u_texture"), 0);
            (gl.uniform_1i)(self.uniform(p, "u_depth"), 1);
            (gl.active_texture)(0x84C1);
            (gl.bind_texture)(0x0DE1, self.shadow_texture);
            (gl.active_texture)(0x84C0);
            let set3 = |name, v: Vec3| (gl.uniform_3f)(self.uniform(p, name), v.x, v.y, v.z);
            set3("u_eye", camera.position);
            set3("u_to_light", self.light.direction.normalized() * -1.0);
            set3("u_light", self.light.color * self.light.intensity);
            set3("u_ambient", self.ambient.color * self.ambient.intensity);
            let [mvp, model_at, normal_at, shadow_at, albedo, surface] =
                ["u_mvp", "u_model", "u_normal", "u_shadow", "u_albedo", "u_surface"].map(|n| self.uniform(p, n));
            (gl.uniform_matrix)(shadow_at, 1, 0, shadow_matrix.m.as_ptr());
            for (mesh, material, model, t) in &models {
                let scale = t.scale.x.abs().max(t.scale.y.abs()).max(t.scale.z.abs());
                if !frustum.intersects_sphere(t.position, mesh.radius * scale) {
                    continue;
                }
                let m = self.materials.get(material).copied().unwrap_or_default();
                let inverse = Vec3::new(1.0 / t.scale.x, 1.0 / t.scale.y, 1.0 / t.scale.z);
                let normal = Mat4::from_quat(t.rotation).mul(Mat4::scale(inverse));
                (gl.uniform_matrix)(mvp, 1, 0, view_proj.mul(*model).m.as_ptr());
                (gl.uniform_matrix)(model_at, 1, 0, model.m.as_ptr());
                (gl.uniform_matrix)(normal_at, 1, 0, normal.m.as_ptr());
                (gl.uniform_4f)(albedo, m.albedo[0], m.albedo[1], m.albedo[2], m.albedo[3]);
                (gl.uniform_2f)(surface, m.metallic, m.roughness);
                let texture = self.textures.get(&m.albedo_texture).copied().unwrap_or(self.white);
                (gl.bind_texture)(0x0DE1, texture);
                (gl.bind_vertex_array)(mesh.vao);
                (gl.draw_elements)(4, mesh.count, 0x1405, null());
            }
            (gl.bind_vertex_array)(0);
            (gl.bind_framebuffer)(0x8CA8, self.msaa);
            (gl.bind_framebuffer)(0x8CA9, self.resolve);
            (gl.blit)(0, 0, w, h, 0, 0, w, h, 0x4000, 0x2600);
            if !self.egl.is_pbuffer {
                (gl.bind_framebuffer)(0x8CA8, self.resolve);
                (gl.bind_framebuffer)(0x8CA9, 0);
                (gl.blit)(0, 0, w, h, 0, 0, w, h, 0x4000, 0x2600);
            }
            let error = (gl.get_error)();
            if error != 0 {
                return Err(GlesError::Gl(format!("GL error {error:#x}")));
            }
        }
        let _ = null_mut::<u8>();
        Ok(())
    }
}

impl Renderer for GlesRenderer {
    type Error = GlesError;

    fn begin_frame(&mut self, camera: &Camera) -> Result<(), Self::Error> {
        self.egl.make_current()?;
        self.camera = *camera;
        self.draws.clear();
        Ok(())
    }

    fn submit_scene(&mut self, scene: &Scene) -> Result<(), Self::Error> {
        self.draws.extend(scene.objects.iter().map(|o| (o.mesh, o.material, o.transform)));
        Ok(())
    }

    fn end_frame(&mut self) -> Result<(), Self::Error> {
        self.draw()?;
        self.drawn = self.draws.len() as u32;
        self.egl.swap_buffers()?;
        self.frames += 1;
        Ok(())
    }

    /// Tightly packed RGB, top row first. The size must be the renderer's.
    fn read_rgb_frame(&mut self, width: u32, height: u32, out: &mut [u8]) -> Result<bool, Self::Error> {
        let pixels = (width * height) as usize;
        if width != self.egl.width || height != self.egl.height || out.len() < pixels * 3 {
            return Err(GlesError::BufferTooSmall);
        }
        self.pixels.resize(pixels * 4, 0);
        unsafe {
            (self.gl.bind_framebuffer)(0x8CA8, self.resolve);
            (self.gl.read_pixels)(0, 0, width as i32, height as i32, 0x1908, 0x1401, self.pixels.as_mut_ptr().cast());
        }
        let row = width as usize * 4;
        for (dst, src) in out.chunks_mut(width as usize * 3).zip(self.pixels.chunks(row).rev()) {
            for (d, s) in dst.chunks_mut(3).zip(src.chunks(4)) {
                d.copy_from_slice(&s[..3]);
            }
        }
        Ok(true)
    }
}

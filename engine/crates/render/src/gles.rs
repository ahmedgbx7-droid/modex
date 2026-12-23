use crate::egl::EglContext;
use crate::gl::GlApi;
use crate::material::{AmbientLight,DirectionalLight,Material};
use crate::math::{Frustum,Mat4};
use crate::mesh::Mesh;
use crate::texture::Texture;
use crate::{Camera,Renderer};
use engine_core::{Scene,Transform,Vec3};
use std::collections::HashMap;

#[derive(Debug)] pub enum GlesError { Egl(crate::egl::EglError), Shader(String), NotReady, BufferTooSmall }
impl std::fmt::Display for GlesError { fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{write!(f,"{self:?}")} }
impl std::error::Error for GlesError {}
impl From<crate::egl::EglError> for GlesError { fn from(e:crate::egl::EglError)->Self{Self::Egl(e)} }

const VS:&str="#version 300 es\nlayout(location=0) in vec3 position;\nuniform mat4 u_mvp;\nvoid main(){gl_Position=u_mvp*vec4(position,1.0);}";
const FS:&str="#version 300 es\nprecision mediump float;\nout vec4 color;\nvoid main(){color=vec4(0.8,0.82,0.9,1.0);}";

pub struct GlesRenderer {
 pub egl:EglContext, gl:GlApi, program:u32, meshes:HashMap<u32,Mesh>, materials:HashMap<u32,Material>, textures:HashMap<u32,Texture>, camera:Camera, view_proj:Mat4, pub light:DirectionalLight, pub ambient:AmbientLight, pub frames:u64, pub drawn:u32, pub culled:u32, ready:bool
}
impl GlesRenderer {
 pub fn with_window(native:*mut std::ffi::c_void,w:u32,h:u32)->Result<Self,GlesError>{Self::from_egl(EglContext::new_window(native,w,h)?)}
 pub fn with_pbuffer(w:u32,h:u32)->Result<Self,GlesError>{Self::from_egl(EglContext::new_pbuffer(w,h)?)}
 fn from_egl(egl:EglContext)->Result<Self,GlesError>{egl.make_current()?;let gl=unsafe{GlApi::load().map_err(GlesError::Shader)?};let program=unsafe{gl.compile_program(VS,FS).map_err(GlesError::Shader)?};let mut r=Self{egl,gl,program,meshes:HashMap::new(),materials:HashMap::new(),textures:HashMap::new(),camera:Camera::default(),view_proj:Mat4::IDENTITY,light:DirectionalLight::default(),ambient:AmbientLight::default(),frames:0,drawn:0,culled:0,ready:true};r.set_mesh(0,Mesh::unit_cube());r.set_material(0,Material::default());Ok(r)}
 pub fn set_mesh(&mut self,id:u32,mesh:Mesh){self.meshes.insert(id,mesh);} pub fn set_material(&mut self,id:u32,m:Material){self.materials.insert(id,m);} pub fn set_texture(&mut self,id:u32,t:Texture){self.textures.insert(id,t);}
 pub fn set_light(&mut self,l:DirectionalLight){self.light=l;} pub fn set_ambient(&mut self,a:AmbientLight){self.ambient=a;}
}
impl Renderer for GlesRenderer {
 type Error=GlesError;
 fn begin_frame(&mut self,camera:&Camera)->Result<(),Self::Error>{if !self.ready{return Err(GlesError::NotReady)}self.egl.make_current()?;self.camera=*camera;self.drawn=0;self.culled=0;let aspect=self.egl.width.max(1) as f32/self.egl.height.max(1) as f32;self.view_proj=Mat4::perspective(camera.fov_y_radians,aspect,camera.near,camera.far).mul(Mat4::look_at(camera.position,camera.position+camera.forward,Vec3::new(0.0,1.0,0.0)));unsafe{self.gl.begin(self.egl.width,self.egl.height)};Ok(())}
 fn submit_scene(&mut self,scene:&Scene)->Result<(),Self::Error>{let frustum=Frustum::from_view_proj(self.view_proj);for obj in &scene.objects{let radius=self.meshes.get(&obj.mesh).map(|m|m.radius).unwrap_or(1.0)*obj.transform.scale.x.max(obj.transform.scale.y).max(obj.transform.scale.z);if !frustum.intersects_sphere(obj.transform.position,radius){self.culled+=1;}else{let _model=Mat4::translation(obj.transform.position).mul(Mat4::from_quat(obj.transform.rotation)).mul(Mat4::scale(obj.transform.scale));self.drawn+=1;}}Ok(())}
 fn end_frame(&mut self)->Result<(),Self::Error>{self.egl.swap_buffers()?;self.frames+=1;Ok(())}
 fn read_rgb_frame(&mut self,width:u32,height:u32,out:&mut [u8])->Result<bool,Self::Error>{let need=(width*height*3) as usize;if out.len()<need{return Err(GlesError::BufferTooSmall)}unsafe{self.gl.read_rgb(width,height,&mut out[..need])};Ok(true)}
}

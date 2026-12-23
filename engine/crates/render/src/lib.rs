//! GPU renderer for the Modex 3D engine.
mod egl; mod gles; mod material; mod math; mod mesh; mod texture;
pub use egl::{EglContext,EglError};
pub use gles::{GlesError,GlesRenderer};
pub use material::{AmbientLight,DirectionalLight,Material};
pub use math::{Frustum,Mat4};
pub use mesh::{Mesh,Vertex};
pub use texture::Texture;
use engine_core::{Scene,Vec3};
#[derive(Clone,Copy,Debug,PartialEq)] pub struct Camera { pub position:Vec3,pub forward:Vec3,pub fov_y_radians:f32,pub near:f32,pub far:f32 }
impl Default for Camera { fn default()->Self { Self{position:Vec3::new(0.0,0.0,5.0),forward:Vec3::new(0.0,0.0,-1.0),fov_y_radians:1.0472,near:0.1,far:1000.0} } }
pub trait Renderer { type Error; fn begin_frame(&mut self,camera:&Camera)->Result<(),Self::Error>; fn submit_scene(&mut self,scene:&Scene)->Result<(),Self::Error>; fn end_frame(&mut self)->Result<(),Self::Error>; fn read_rgb_frame(&mut self,_width:u32,_height:u32,_out:&mut [u8])->Result<bool,Self::Error>{Ok(false)} }
#[derive(Default)] pub struct NullRenderer { pub frames:u64,pub submitted_objects:usize }
impl Renderer for NullRenderer { type Error=core::convert::Infallible; fn begin_frame(&mut self,_:&Camera)->Result<(),Self::Error>{self.submitted_objects=0;Ok(())} fn submit_scene(&mut self,s:&Scene)->Result<(),Self::Error>{self.submitted_objects+=s.objects.len();Ok(())} fn end_frame(&mut self)->Result<(),Self::Error>{self.frames+=1;Ok(())} fn read_rgb_frame(&mut self,_:u32,_:u32,out:&mut [u8])->Result<bool,Self::Error>{let shade=(self.frames as u8).wrapping_mul(3); for px in out.chunks_exact_mut(3){px[0]=shade;px[1]=64;px[2]=128;} Ok(true)} }
#[cfg(test)] mod tests { use super::*; use engine_core::{EntityId,SceneObject,Transform}; #[test] fn null_counts(){let mut r=NullRenderer::default();r.begin_frame(&Camera::default()).unwrap();r.submit_scene(&Scene{objects:vec![SceneObject{id:EntityId(0),transform:Transform::identity(),mesh:0,material:0}]}).unwrap();r.end_frame().unwrap();assert_eq!(r.frames,1);assert_eq!(r.submitted_objects,1);} }

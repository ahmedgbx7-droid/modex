use engine_core::{Scene, Vec3};
#[derive(Clone, Copy, Debug, PartialEq)] pub struct Camera { pub position:Vec3, pub forward:Vec3, pub fov_y_radians:f32, pub near:f32, pub far:f32 }
impl Default for Camera { fn default()->Self { Self { position:Vec3::new(0.0,0.0,5.0),forward:Vec3::new(0.0,0.0,-1.0),fov_y_radians:1.0472,near:0.1,far:1000.0 } } }
pub trait Renderer { type Error; fn begin_frame(&mut self,camera:&Camera)->Result<(),Self::Error>; fn submit_scene(&mut self,scene:&Scene)->Result<(),Self::Error>; fn end_frame(&mut self)->Result<(),Self::Error>; }
#[derive(Default)] pub struct NullRenderer { pub frames:u64, pub submitted_objects:usize }
impl Renderer for NullRenderer { type Error=core::convert::Infallible; fn begin_frame(&mut self,_:&Camera)->Result<(),Self::Error> { self.submitted_objects=0; Ok(()) } fn submit_scene(&mut self,s:&Scene)->Result<(),Self::Error> { self.submitted_objects+=s.objects.len(); Ok(()) } fn end_frame(&mut self)->Result<(),Self::Error> { self.frames+=1; Ok(()) } }

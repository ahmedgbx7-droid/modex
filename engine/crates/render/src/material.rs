//! Materials and lighting.
use engine_core::Vec3;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub albedo:[f32;4], pub metallic:f32, pub roughness:f32,
    pub albedo_texture:u32, pub normal_texture:u32, pub transmission:f32,
}
impl Default for Material {
    fn default()->Self { Self{albedo:[0.8,0.8,0.8,1.0],metallic:0.0,roughness:0.5,albedo_texture:u32::MAX,normal_texture:u32::MAX,transmission:0.0} }
}
impl Material {
    pub fn solid(r:f32,g:f32,b:f32)->Self { Self{albedo:[r,g,b,1.0],..Default::default()} }
    pub fn glass(r:f32,g:f32,b:f32,transmission:f32)->Self { Self{albedo:[r,g,b,transmission.clamp(0.0,1.0)],roughness:0.08,transmission:transmission.clamp(0.0,1.0),..Default::default()} }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectionalLight { pub direction:Vec3, pub color:Vec3, pub intensity:f32 }
impl Default for DirectionalLight {
    fn default()->Self { Self{direction:Vec3::new(-0.4,-1.0,-0.3).normalized(),color:Vec3::new(1.0,1.0,1.0),intensity:1.0} }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AmbientLight { pub color:Vec3, pub intensity:f32 }
impl Default for AmbientLight {
    fn default()->Self { Self{color:Vec3::new(1.0,1.0,1.0),intensity:0.15} }
}

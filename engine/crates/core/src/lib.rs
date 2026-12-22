use core::ops::{Add, AddAssign, Mul, Sub, SubAssign};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 { pub x: f32, pub y: f32, pub z: f32 }
impl Vec3 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };
    pub const fn new(x: f32, y: f32, z: f32) -> Self { Self { x, y, z } }
    pub fn dot(self, o: Self) -> f32 { self.x*o.x + self.y*o.y + self.z*o.z }
    pub fn length(self) -> f32 { self.dot(self).sqrt() }
    pub fn normalized(self) -> Self { let n = self.length(); if n > f32::EPSILON { self * (1.0/n) } else { Self::ZERO } }
}
impl Add for Vec3 { type Output=Self; fn add(self,o:Self)->Self { Self::new(self.x+o.x,self.y+o.y,self.z+o.z) } }
impl AddAssign for Vec3 { fn add_assign(&mut self,o:Self) { *self=*self+o; } }
impl Sub for Vec3 { type Output=Self; fn sub(self,o:Self)->Self { Self::new(self.x-o.x,self.y-o.y,self.z-o.z) } }
impl SubAssign for Vec3 { fn sub_assign(&mut self,o:Self) { *self=*self-o; } }
impl Mul<f32> for Vec3 { type Output=Self; fn mul(self,s:f32)->Self { Self::new(self.x*s,self.y*s,self.z*s) } }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Transform { pub position: Vec3, pub rotation: Vec3, pub scale: Vec3 }
impl Transform { pub fn identity() -> Self { Self { position: Vec3::ZERO, rotation: Vec3::ZERO, scale: Vec3::new(1.0,1.0,1.0) } } }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)] pub struct EntityId(pub u32);
#[derive(Clone, Debug, PartialEq)] pub struct SceneObject { pub id: EntityId, pub transform: Transform, pub mesh: u32, pub material: u32 }
#[derive(Clone, Debug, Default, PartialEq)] pub struct Scene { pub objects: Vec<SceneObject> }
#[derive(Clone, Copy, Debug, PartialEq)] pub struct FrameInfo { pub frame: u64, pub time: f64, pub delta: f32 }
impl FrameInfo { pub fn new(frame:u64,time:f64,delta:f32)->Self { Self { frame,time,delta } } }
#[cfg(test)] mod tests { use super::*; #[test] fn math() { assert!((Vec3::new(3.0,4.0,0.0).length()-5.0).abs()<0.001); } }

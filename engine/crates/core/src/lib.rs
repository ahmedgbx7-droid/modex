use core::ops::{Add, AddAssign, Mul, Sub, SubAssign};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 { pub x:f32, pub y:f32, pub z:f32 }
impl Vec3 {
    pub const ZERO:Self=Self{x:0.0,y:0.0,z:0.0};
    pub const fn new(x:f32,y:f32,z:f32)->Self { Self{x,y,z} }
    pub fn dot(self,o:Self)->f32 { self.x*o.x+self.y*o.y+self.z*o.z }
    pub fn length(self)->f32 { self.dot(self).sqrt() }
    pub fn normalized(self)->Self { let n=self.length(); if n>f32::EPSILON { self*(1.0/n) } else { Self::ZERO } }
}
impl Add for Vec3 { type Output=Self; fn add(self,o:Self)->Self { Self::new(self.x+o.x,self.y+o.y,self.z+o.z) } }
impl AddAssign for Vec3 { fn add_assign(&mut self,o:Self){*self=*self+o;} }
impl Sub for Vec3 { type Output=Self; fn sub(self,o:Self)->Self { Self::new(self.x-o.x,self.y-o.y,self.z-o.z) } }
impl SubAssign for Vec3 { fn sub_assign(&mut self,o:Self){*self=*self-o;} }
impl Mul<f32> for Vec3 { type Output=Self; fn mul(self,s:f32)->Self { Self::new(self.x*s,self.y*s,self.z*s) } }

pub fn cross(a:Vec3,b:Vec3)->Vec3 { Vec3::new(a.y*b.z-a.z*b.y,a.z*b.x-a.x*b.z,a.x*b.y-a.y*b.x) }
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Quat { pub w:f32, pub v:Vec3 }
impl Default for Quat { fn default()->Self { Self::IDENTITY } }
impl Quat {
 pub const IDENTITY:Self=Self{w:1.0,v:Vec3::ZERO};
 pub fn from_axis_angle(axis:Vec3,angle:f32)->Self { let(s,c)=(angle*0.5).sin_cos(); Self{w:c,v:axis.normalized()*s} }
 pub fn conjugate(self)->Self { Self{w:self.w,v:self.v*-1.0} }
 pub fn rotate(self,p:Vec3)->Vec3 { let t=cross(self.v,p)*2.0; p+t*self.w+cross(self.v,t) }
 pub fn integrate(self,omega:Vec3,dt:f32)->Self { let speed=omega.length(); if speed*dt<=f32::EPSILON{return self;} let d=Self::from_axis_angle(omega,speed*dt); let q=Self{w:d.w*self.w-d.v.dot(self.v),v:self.v*d.w+d.v*self.w+cross(d.v,self.v)}; let n=(q.w*q.w+q.v.dot(q.v)).sqrt(); Self{w:q.w/n,v:q.v*(1.0/n)} }
 pub fn to_euler(self)->Vec3 { let(w,x,y,z)=(self.w,self.v.x,self.v.y,self.v.z); Vec3::new((2.0*(w*x+y*z)).atan2(1.0-2.0*(x*x+y*y)),(2.0*(w*y-z*x)).clamp(-1.0,1.0).asin(),(2.0*(w*z+x*y)).atan2(1.0-2.0*(y*y+z*z))) }
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Transform { pub position:Vec3, pub rotation:Quat, pub scale:Vec3 }
impl Transform { pub fn identity()->Self { Self{position:Vec3::ZERO,rotation:Quat::IDENTITY,scale:Vec3::new(1.0,1.0,1.0)} } }
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Hash)] pub struct EntityId(pub u32);
#[derive(Clone,Debug,PartialEq)] pub struct SceneObject { pub id:EntityId,pub transform:Transform,pub mesh:u32,pub material:u32 }
#[derive(Clone,Debug,Default,PartialEq)] pub struct Scene { pub objects:Vec<SceneObject> }
#[derive(Clone,Copy,Debug,PartialEq)] pub struct FrameInfo { pub frame:u64,pub time:f64,pub delta:f32 }
impl FrameInfo { pub fn new(frame:u64,time:f64,delta:f32)->Self { Self{frame,time,delta} } }
#[cfg(test)] mod tests { use super::*; #[test] fn math(){assert!((Vec3::new(3.0,4.0,0.0).length()-5.0).abs()<0.001); assert_eq!(Quat::IDENTITY.rotate(Vec3::new(1.0,2.0,3.0)),Vec3::new(1.0,2.0,3.0));} }

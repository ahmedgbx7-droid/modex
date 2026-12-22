//! Column-major 4x4 matrices and frustum helpers for GLES 3.0.
use engine_core::Vec3;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4 { pub m: [f32; 16] }
impl Mat4 {
    pub const IDENTITY: Self = Self { m: [1.0,0.0,0.0,0.0, 0.0,1.0,0.0,0.0, 0.0,0.0,1.0,0.0, 0.0,0.0,0.0,1.0] };
    pub fn perspective(fov_y:f32, aspect:f32, near:f32, far:f32)->Self {
        let f=1.0/(fov_y*0.5).tan(); let nf=1.0/(near-far);
        Self{m:[f/aspect,0.0,0.0,0.0, 0.0,f,0.0,0.0, 0.0,0.0,(far+near)*nf,-1.0, 0.0,0.0,2.0*far*near*nf,0.0]}
    }
    pub fn look_at(eye:Vec3, target:Vec3, up:Vec3)->Self {
        let f=(target-eye).normalized(); let s=cross(f,up.normalized()).normalized(); let u=cross(s,f);
        Self{m:[s.x,u.x,-f.x,0.0, s.y,u.y,-f.y,0.0, s.z,u.z,-f.z,0.0, -s.dot(eye),-u.dot(eye),f.dot(eye),1.0]}
    }
    pub fn translation(t:Vec3)->Self { let mut m=Self::IDENTITY; m.m[12]=t.x; m.m[13]=t.y; m.m[14]=t.z; m }
    pub fn scale(s:Vec3)->Self { let mut m=Self::IDENTITY; m.m[0]=s.x; m.m[5]=s.y; m.m[10]=s.z; m }
    pub fn from_euler(rot:Vec3)->Self {
        let (cx,sx)=(rot.x.cos(),rot.x.sin()); let (cy,sy)=(rot.y.cos(),rot.y.sin()); let (cz,sz)=(rot.z.cos(),rot.z.sin());
        Self{m:[cy*cz, sx*sy*cz+cx*sz, -cx*sy*cz+sx*sz,0.0, -cy*sz, -sx*sy*sz+cx*cz, cx*sy*sz+sx*cz,0.0, sy, -sx*cy, cx*cy,0.0, 0.0,0.0,0.0,1.0]}
    }
    pub fn mul(self,o:Self)->Self {
        let mut out=[0.0;16];
        for col in 0..4 { for row in 0..4 {
            out[col*4+row]=self.m[row]*o.m[col*4]+self.m[4+row]*o.m[col*4+1]+self.m[8+row]*o.m[col*4+2]+self.m[12+row]*o.m[col*4+3];
        }}
        Self{m:out}
    }
    pub fn transform_point(self,p:Vec3)->Vec3 {
        let x=self.m[0]*p.x+self.m[4]*p.y+self.m[8]*p.z+self.m[12];
        let y=self.m[1]*p.x+self.m[5]*p.y+self.m[9]*p.z+self.m[13];
        let z=self.m[2]*p.x+self.m[6]*p.y+self.m[10]*p.z+self.m[14];
        let w=self.m[3]*p.x+self.m[7]*p.y+self.m[11]*p.z+self.m[15];
        if w.abs()>f32::EPSILON { Vec3::new(x/w,y/w,z/w) } else { Vec3::new(x,y,z) }
    }
}
fn cross(a:Vec3,b:Vec3)->Vec3 { Vec3::new(a.y*b.z-a.z*b.y, a.z*b.x-a.x*b.z, a.x*b.y-a.y*b.x) }
#[derive(Clone, Copy, Debug)]
pub struct Frustum { pub planes: [[f32;4];6] }
impl Frustum {
    pub fn from_view_proj(vp:Mat4)->Self {
        let m=&vp.m; let row=|r:usize|[m[r],m[4+r],m[8+r],m[12+r]];
        let (r0,r1,r2,r3)=(row(0),row(1),row(2),row(3));
        let add=|a:[f32;4],b:[f32;4]|[a[0]+b[0],a[1]+b[1],a[2]+b[2],a[3]+b[3]];
        let sub=|a:[f32;4],b:[f32;4]|[a[0]-b[0],a[1]-b[1],a[2]-b[2],a[3]-b[3]];
        let norm=|p:[f32;4]|{ let l=(p[0]*p[0]+p[1]*p[1]+p[2]*p[2]).sqrt(); if l>f32::EPSILON {[p[0]/l,p[1]/l,p[2]/l,p[3]/l]} else {p} };
        Self{planes:[norm(add(r3,r0)),norm(sub(r3,r0)),norm(add(r3,r1)),norm(sub(r3,r1)),norm(add(r3,r2)),norm(sub(r3,r2))]}
    }
    pub fn intersects_sphere(&self,c:Vec3,r:f32)->bool {
        for p in &self.planes { if p[0]*c.x+p[1]*c.y+p[2]*c.z+p[3] < -r { return false; } }
        true
    }
}
#[cfg(test)] mod tests { use super::*; #[test] fn identity_point(){ let p=Mat4::IDENTITY.transform_point(Vec3::new(1.0,2.0,3.0)); assert!((p.x-1.0).abs()<1e-5);} }

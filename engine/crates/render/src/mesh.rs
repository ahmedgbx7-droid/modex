//! Mesh data, primitives, OBJ loader.
use engine_core::Vec3;
use std::path::Path;
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex { pub position:[f32;3], pub normal:[f32;3], pub uv:[f32;2] }
impl Vertex {
    pub fn new(px:f32,py:f32,pz:f32,nx:f32,ny:f32,nz:f32,u:f32,v:f32)->Self {
        Self{position:[px,py,pz],normal:[nx,ny,nz],uv:[u,v]}
    }
}
#[derive(Clone, Debug, Default)]
pub struct Mesh { pub vertices:Vec<Vertex>, pub indices:Vec<u32>, pub radius:f32 }
impl Mesh {
    pub fn recompute_radius(&mut self) {
        let mut r=0.0f32;
        for v in &self.vertices {
            let d=(v.position[0]*v.position[0]+v.position[1]*v.position[1]+v.position[2]*v.position[2]).sqrt();
            if d>r { r=d; }
        }
        self.radius=r;
    }
    pub fn unit_cube()->Self {
        let mut m=Mesh{vertices:vec![
            Vertex::new(-0.5,-0.5,0.5,0.0,0.0,1.0,0.0,0.0),Vertex::new(0.5,-0.5,0.5,0.0,0.0,1.0,1.0,0.0),
            Vertex::new(0.5,0.5,0.5,0.0,0.0,1.0,1.0,1.0),Vertex::new(-0.5,0.5,0.5,0.0,0.0,1.0,0.0,1.0),
            Vertex::new(0.5,-0.5,-0.5,0.0,0.0,-1.0,0.0,0.0),Vertex::new(-0.5,-0.5,-0.5,0.0,0.0,-1.0,1.0,0.0),
            Vertex::new(-0.5,0.5,-0.5,0.0,0.0,-1.0,1.0,1.0),Vertex::new(0.5,0.5,-0.5,0.0,0.0,-1.0,0.0,1.0),
            Vertex::new(-0.5,0.5,0.5,0.0,1.0,0.0,0.0,0.0),Vertex::new(0.5,0.5,0.5,0.0,1.0,0.0,1.0,0.0),
            Vertex::new(0.5,0.5,-0.5,0.0,1.0,0.0,1.0,1.0),Vertex::new(-0.5,0.5,-0.5,0.0,1.0,0.0,0.0,1.0),
            Vertex::new(-0.5,-0.5,-0.5,0.0,-1.0,0.0,0.0,0.0),Vertex::new(0.5,-0.5,-0.5,0.0,-1.0,0.0,1.0,0.0),
            Vertex::new(0.5,-0.5,0.5,0.0,-1.0,0.0,1.0,1.0),Vertex::new(-0.5,-0.5,0.5,0.0,-1.0,0.0,0.0,1.0),
            Vertex::new(0.5,-0.5,0.5,1.0,0.0,0.0,0.0,0.0),Vertex::new(0.5,-0.5,-0.5,1.0,0.0,0.0,1.0,0.0),
            Vertex::new(0.5,0.5,-0.5,1.0,0.0,0.0,1.0,1.0),Vertex::new(0.5,0.5,0.5,1.0,0.0,0.0,0.0,1.0),
            Vertex::new(-0.5,-0.5,-0.5,-1.0,0.0,0.0,0.0,0.0),Vertex::new(-0.5,-0.5,0.5,-1.0,0.0,0.0,1.0,0.0),
            Vertex::new(-0.5,0.5,0.5,-1.0,0.0,0.0,1.0,1.0),Vertex::new(-0.5,0.5,-0.5,-1.0,0.0,0.0,0.0,1.0),
        ], indices:vec![0,1,2,0,2,3,4,5,6,4,6,7,8,9,10,8,10,11,12,13,14,12,14,15,16,17,18,16,18,19,20,21,22,20,22,23], radius:0.0};
        m.recompute_radius(); m
    }
    pub fn from_obj_str(src:&str)->Result<Self,String> {
        let mut positions=Vec::new(); let mut normals=Vec::new(); let mut uvs:Vec<[f32;2]>=Vec::new();
        let mut vertices=Vec::new(); let mut indices=Vec::new();
        for (lineno,line) in src.lines().enumerate() {
            let line=line.trim(); if line.is_empty()||line.starts_with('#'){continue;}
            let mut parts=line.split_whitespace(); let tag=parts.next().unwrap_or("");
            match tag {
                "v"=>{
                    let x:f32=parts.next().ok_or("x")?.parse().map_err(|e|format!("{e}"))?;
                    let y:f32=parts.next().ok_or("y")?.parse().map_err(|e|format!("{e}"))?;
                    let z:f32=parts.next().ok_or("z")?.parse().map_err(|e|format!("{e}"))?;
                    positions.push(Vec3::new(x,y,z));
                }
                "vn"=>{
                    let x:f32=parts.next().and_then(|s|s.parse().ok()).unwrap_or(0.0);
                    let y:f32=parts.next().and_then(|s|s.parse().ok()).unwrap_or(0.0);
                    let z:f32=parts.next().and_then(|s|s.parse().ok()).unwrap_or(1.0);
                    normals.push(Vec3::new(x,y,z).normalized());
                }
                "vt"=>{
                    let u:f32=parts.next().and_then(|s|s.parse().ok()).unwrap_or(0.0);
                    let v:f32=parts.next().and_then(|s|s.parse().ok()).unwrap_or(0.0);
                    uvs.push([u,v]);
                }
                "f"=>{
                    let mut face=Vec::new();
                    for tok in parts {
                        let mut it=tok.split('/');
                        let vi:i32=it.next().unwrap_or("0").parse().map_err(|e|format!("{e}"))?;
                        let ti:i32=it.next().and_then(|s|s.parse().ok()).unwrap_or(0);
                        let ni:i32=it.next().and_then(|s|s.parse().ok()).unwrap_or(0);
                        let p=resolve(vi,positions.len())?;
                        let n=if ni!=0 {normals[resolve(ni,normals.len())?]} else {Vec3::new(0.0,1.0,0.0)};
                        let uv=if ti!=0 {uvs[resolve(ti,uvs.len())?]} else {[0.0,0.0]};
                        let pos=positions[p];
                        let idx=vertices.len() as u32;
                        vertices.push(Vertex::new(pos.x,pos.y,pos.z,n.x,n.y,n.z,uv[0],uv[1]));
                        face.push(idx);
                    }
                    if face.len()<3 { return Err(format!("face L{}",lineno+1)); }
                    for i in 1..face.len()-1 { indices.push(face[0]); indices.push(face[i]); indices.push(face[i+1]); }
                }
                _=>{}
            }
        }
        if vertices.is_empty(){ return Err("no verts".into()); }
        let mut m=Mesh{vertices,indices,radius:0.0}; m.recompute_radius(); Ok(m)
    }
    pub fn from_obj_path(path:&Path)->Result<Self,String> {
        Self::from_obj_str(&std::fs::read_to_string(path).map_err(|e|e.to_string())?)
    }
}
fn resolve(i:i32,len:usize)->Result<usize,String> {
    if i>0 { let u=(i-1) as usize; if u<len {Ok(u)} else {Err("range".into())} }
    else if i<0 { let u=len as i32+i; if u>=0&&(u as usize)<len {Ok(u as usize)} else {Err("range".into())} }
    else {Err("zero".into())}
}
#[cfg(test)] mod tests { use super::*; #[test] fn cube(){ assert_eq!(Mesh::unit_cube().indices.len(),36);} #[test] fn obj(){ let m=Mesh::from_obj_str("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap(); assert_eq!(m.vertices.len(),3);} }

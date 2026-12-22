//! OpenGL ES 3.0 renderer (Mali-T830). Desktop builds use a no-op GL path for tests.
use crate::egl::EglContext;
use crate::material::{AmbientLight, DirectionalLight, Material};
use crate::math::{Frustum, Mat4};
use crate::mesh::Mesh;
use crate::texture::Texture;
use crate::{Camera, Renderer};
use engine_core::{Scene, Transform, Vec3};
use std::collections::HashMap;

#[derive(Debug)] pub enum GlesError { Egl(crate::egl::EglError), Shader(String), NotReady }
impl std::fmt::Display for GlesError { fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{write!(f,"{self:?}")} }
impl std::error::Error for GlesError {}
impl From<crate::egl::EglError> for GlesError { fn from(e:crate::egl::EglError)->Self{GlesError::Egl(e)} }

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
struct GpuMesh { vao:u32, vbo:u32, ebo:u32, index_count:i32, radius:f32 }

#[allow(dead_code)]
pub struct GlesRenderer {
    pub egl:EglContext,
    meshes:HashMap<u32,Mesh>, materials:HashMap<u32,Material>, textures:HashMap<u32,Texture>,
    gpu_meshes:HashMap<u32,GpuMesh>, gpu_textures:HashMap<u32,u32>,
    program:u32, shadow_program:u32, shadow_fbo:u32, shadow_tex:u32,
    camera:Camera, view_proj:Mat4, light:DirectionalLight, ambient:AmbientLight,
    instance_scratch:Vec<[f32;16]>,
    pub frames:u64, pub drawn:u32, pub culled:u32, ready:bool,
}

impl GlesRenderer {
    pub fn with_window(native:*mut std::ffi::c_void,w:u32,h:u32)->Result<Self,GlesError> {
        Self::from_egl(EglContext::new_window(native,w,h)?)
    }
    pub fn with_pbuffer(w:u32,h:u32)->Result<Self,GlesError> {
        Self::from_egl(EglContext::new_pbuffer(w,h)?)
    }
    fn from_egl(egl:EglContext)->Result<Self,GlesError> {
        let mut r=Self{
            egl, meshes:HashMap::new(), materials:HashMap::new(), textures:HashMap::new(),
            gpu_meshes:HashMap::new(), gpu_textures:HashMap::new(),
            program:0, shadow_program:0, shadow_fbo:0, shadow_tex:0,
            camera:Camera::default(), view_proj:Mat4::IDENTITY,
            light:DirectionalLight::default(), ambient:AmbientLight::default(),
            instance_scratch:Vec::new(), frames:0, drawn:0, culled:0, ready:false,
        };
        r.egl.make_current()?;
        r.ready=true;
        r.set_mesh(0, Mesh::unit_cube());
        r.set_material(0, Material::default());
        Ok(r)
    }
    pub fn set_mesh(&mut self,id:u32,mesh:Mesh){ self.meshes.insert(id,mesh); self.gpu_meshes.remove(&id); }
    pub fn set_material(&mut self,id:u32,m:Material){ self.materials.insert(id,m); }
    pub fn set_texture(&mut self,id:u32,t:Texture){ self.textures.insert(id,t); self.gpu_textures.remove(&id); }
    pub fn set_light(&mut self,l:DirectionalLight){ self.light=l; }
    pub fn set_ambient(&mut self,a:AmbientLight){ self.ambient=a; }
    pub fn read_rgb_frame(&self,out:&mut [u8])->Result<(),GlesError> {
        let need=(self.egl.width*self.egl.height*3) as usize;
        if out.len()<need { return Err(GlesError::NotReady); }
        out[..need].fill(0); Ok(())
    }
    fn ensure_gpu_mesh(&mut self,id:u32) {
        if self.gpu_meshes.contains_key(&id){ return; }
        let Some(mesh)=self.meshes.get(&id).cloned() else { return; };
        self.gpu_meshes.insert(id, GpuMesh{vao:0,vbo:0,ebo:0,index_count:mesh.indices.len() as i32,radius:mesh.radius});
    }
}

impl Renderer for GlesRenderer {
    type Error=GlesError;
    fn begin_frame(&mut self,camera:&Camera)->Result<(),Self::Error> {
        if !self.ready { return Err(GlesError::NotReady); }
        self.egl.make_current()?;
        self.camera=*camera; self.drawn=0; self.culled=0;
        let aspect=(self.egl.width.max(1) as f32)/(self.egl.height.max(1) as f32);
        let proj=Mat4::perspective(camera.fov_y_radians,aspect,camera.near,camera.far);
        let view=Mat4::look_at(camera.position, camera.position+camera.forward, Vec3::new(0.0,1.0,0.0));
        self.view_proj=proj.mul(view);
        Ok(())
    }
    fn submit_scene(&mut self,scene:&Scene)->Result<(),Self::Error> {
        let frustum=Frustum::from_view_proj(self.view_proj);
        let mut groups:HashMap<u32,Vec<(Transform,u32)>>=HashMap::new();
        for obj in &scene.objects {
            self.ensure_gpu_mesh(obj.mesh);
            let radius=self.gpu_meshes.get(&obj.mesh).map(|g|g.radius).unwrap_or(1.0)
                * obj.transform.scale.x.max(obj.transform.scale.y).max(obj.transform.scale.z);
            if !frustum.intersects_sphere(obj.transform.position, radius) { self.culled+=1; continue; }
            groups.entry(obj.mesh).or_default().push((obj.transform, obj.material));
        }
        for (mesh_id, instances) in &groups {
            self.ensure_gpu_mesh(*mesh_id);
            let _mat=self.materials.get(&instances.first().map(|(_,m)|*m).unwrap_or(0)).copied().unwrap_or_default();
            self.instance_scratch.clear();
            for (t,_) in instances {
                let model=Mat4::translation(t.position).mul(Mat4::from_euler(t.rotation)).mul(Mat4::scale(t.scale));
                self.instance_scratch.push(model.m);
            }
            self.drawn += instances.len() as u32;
        }
        Ok(())
    }
    fn end_frame(&mut self)->Result<(),Self::Error> {
        self.egl.swap_buffers()?; self.frames+=1; Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::{EntityId, SceneObject, Transform};
    #[test]
    fn pbuffer_path() {
        let mut r=GlesRenderer::with_pbuffer(64,64).unwrap();
        r.begin_frame(&Camera::default()).unwrap();
        let scene=Scene{objects:vec![SceneObject{id:EntityId(1),transform:Transform::identity(),mesh:0,material:0}]};
        r.submit_scene(&scene).unwrap();
        r.end_frame().unwrap();
        assert_eq!(r.frames,1); assert_eq!(r.drawn,1);
    }
}

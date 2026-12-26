//! Adapter from the editable scene format to the GLES renderer's core scene.
use crate::{GlesRenderer, Material, Mesh, Vertex};
use engine_core::{EntityId, Quat, Scene as CoreScene, SceneObject, Transform, Vec3};
use engine_scene::{Kind, Shading, Scene};

const STUDIO_SCENE: &str = include_str!("../../../examples/scenes/studio.scene");
fn qmul(a: Quat, b: Quat) -> Quat {
    Quat { w: a.w * b.w - a.v.dot(b.v), v: a.v * b.w + b.v * a.w + engine_core::cross(a.v, b.v) }
}

fn gpu_material(source: &engine_scene::Material) -> Material {
    let colour = source.colour;
    let mut gpu = Material::solid(colour.x, colour.y, colour.z);
    match source.shading {
        Shading::Diffuse => {}
        Shading::Metal { roughness } => { gpu.metallic = 1.0; gpu.roughness = roughness; }
        Shading::Principled { metallic, roughness, transmission, .. } => {
            if transmission > 0.5 {
                gpu = Material::glass(colour.x, colour.y, colour.z, 0.75);
            } else {
                gpu.metallic = metallic;
                gpu.roughness = roughness;
            }
        }
        Shading::Glass { .. } => { gpu = Material::glass(colour.x, colour.y, colour.z, 0.75); }
    }
    gpu
}

fn object_transform(scene: &Scene, index: usize) -> Transform {
    let object = &scene.objects[index];
    let rx = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), object.rotation.x.to_radians());
    let ry = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), object.rotation.y.to_radians());
    let rz = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), object.rotation.z.to_radians());
    Transform { position: scene.point(index, 0.0, Vec3::ZERO), rotation: qmul(qmul(rx, ry), rz), scale: object.scale }
}

impl GlesRenderer {
    /// Transform already uploaded objects to match the scene and paint the selected
    /// one orange. Meshes are not uploaded again.
    pub fn sync_editable_scene(&mut self, scene: &Scene, world: &mut CoreScene, selected: Option<usize>) {
        for drawn in &mut world.objects {
            let index = drawn.mesh as usize;
            drawn.transform = object_transform(scene, index);
            let Kind::Mesh { material, .. } = scene.objects[index].kind else { continue };
            let gpu = if selected == Some(index) {
                Material::solid(1.0, 0.45, 0.05)
            } else {
                gpu_material(&scene.materials[material])
            };
            self.set_material(index as u32, gpu);
        }
    }

    /// Upload every editable mesh through `Object::mesh()` and return the
    /// engine-core draw list consumed by the existing GLES renderer.
    pub fn upload_editable_scene(&mut self, scene: &Scene) -> CoreScene {
        let mut world = CoreScene::default();
        for (index, object) in scene.objects.iter().enumerate() {
            let Kind::Mesh { material, .. } = object.kind else { continue };
            let Some(data) = object.mesh() else { continue };
            let vertices = data.vertices.iter().map(|v| Vertex { position: v.position, normal: v.normal, uv: v.uv }).collect();
            self.set_mesh(index as u32, Mesh { vertices, indices: data.indices.clone(), radius: 0.0 });
            self.set_material(index as u32, gpu_material(&scene.materials[material]));
            world.objects.push(SceneObject { id: EntityId(index as u32), mesh: index as u32, material: index as u32, transform: object_transform(scene, index) });
        }
        world
    }

    /// Embedded scene used by the NativeActivity APK, so it needs no Java or
    /// filesystem access on the phone.
    pub fn upload_embedded_studio(&mut self) -> Result<CoreScene, String> {
        let scene = Scene::parse(STUDIO_SCENE)?;
        Ok(self.upload_editable_scene(&scene))
    }
}

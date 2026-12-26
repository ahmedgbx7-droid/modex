//! Adapter from the editable scene format to the GLES renderer's core scene.
use crate::{Camera, DirectionalLight, GlesRenderer, Material, Mesh, Texture, Vertex};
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
            let source = &scene.materials[material];
            let mesh = if source.texture.is_some() { object.textured_mesh() } else { object.mesh() };
            let Some(data) = mesh else { continue };
            let [su, sv] = source.texture.as_ref().map_or([1.0, 1.0], |t| t.tile);
            let vertices = data.vertices.iter().map(|v| Vertex { position: v.position, normal: v.normal, uv: [v.uv[0] * su, v.uv[1] * sv] }).collect();
            self.set_mesh(index as u32, Mesh { vertices, indices: data.indices.clone(), radius: 0.0 });
            let mut gpu = gpu_material(source);
            if let Some(t) = &source.texture {
                let data = &t.data;
                self.set_texture(index as u32, Texture { width: data.width, height: data.height, rgba: data.rgba.clone() });
                gpu.albedo_texture = index as u32;
            }
            self.set_material(index as u32, gpu);
            world.objects.push(SceneObject { id: EntityId(index as u32), mesh: index as u32, material: index as u32, transform: object_transform(scene, index) });
        }
        world
    }

    /// Take the sky and sun from the scene, and return its first camera at `time`.
    pub fn apply_editable_view(&mut self, scene: &Scene, time: f32) -> Option<Camera> {
        if let Some([horizon, zenith]) = scene.world {
            self.background = horizon;
            self.sky_bottom = horizon;
            self.sky_top = zenith;
        }
        if let Some((towards, colour)) = scene.sun {
            self.set_light(DirectionalLight { direction: towards.normalized() * -1.0, color: colour, intensity: 1.0 });
        }
        scene.objects.iter().enumerate().find_map(|(index, object)| {
            let Kind::Camera { fov, .. } = object.kind else { return None };
            let position = scene.point(index, time, Vec3::ZERO);
            let forward = (scene.point(index, time, Vec3::new(0.0, 0.0, -1.0)) - position).normalized();
            Some(Camera { position, forward, fov_y_radians: fov.to_radians(), near: 0.05, far: 100.0 })
        })
    }

    /// Embedded scene used by the NativeActivity APK, so it needs no Java or
    /// filesystem access on the phone.
    pub fn upload_embedded_studio(&mut self) -> Result<CoreScene, String> {
        let scene = Scene::parse(STUDIO_SCENE)?;
        Ok(self.upload_editable_scene(&scene))
    }
}

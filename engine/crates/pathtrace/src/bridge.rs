//! Turns an editable scene into a path-traceable one at a moment in time.
use crate::{Camera, Light, Material, Scene, SceneBuilder, Surface};
use engine_core::Vec3;
use engine_scene::{Kind, Shading};

pub fn from_scene(source: &engine_scene::Scene, time: f32) -> Result<(Scene, Camera), String> {
    let mut b = SceneBuilder::default();
    for m in &source.materials {
        let surface = match m.shading {
            Shading::Diffuse => Surface::Diffuse,
            Shading::Metal { roughness } => Surface::Metal { roughness },
            Shading::Glass { ior } => Surface::Dielectric { ior, priority: 1, absorb: Vec3::ZERO },
        };
        b.material(Material { colour: m.colour, texture: None, surface });
    }
    let mut camera = None;
    for (i, object) in source.objects.iter().enumerate() {
        let point = |x, y, z| source.point(i, time, Vec3::new(x, y, z));
        match &object.kind {
            Kind::Empty => {}
            Kind::Mesh { material, .. } => {
                let Some(mut mesh) = object.mesh() else { continue };
                for v in &mut mesh.vertices {
                    let [x, y, z] = v.position;
                    let p = point(x, y, z);
                    let n = source.normal(i, time, Vec3::new(v.normal[0], v.normal[1], v.normal[2]));
                    v.position = [p.x, p.y, p.z];
                    v.normal = [n.x, n.y, n.z];
                }
                b.add(&mesh, *material as u32, Vec3::ZERO);
            }
            Kind::Light { emission } => {
                let corner = point(-0.5, -0.5, 0.0);
                // u = local Y, v = local X: the lit side is local -Z.
                b.lights.push(Light {
                    corner,
                    u: point(-0.5, 0.5, 0.0) - corner,
                    v: point(0.5, -0.5, 0.0) - corner,
                    emission: *emission,
                });
            }
            Kind::Camera { fov, aperture, focus } => {
                let eye = point(0.0, 0.0, 0.0);
                let forward = (point(0.0, 0.0, -1.0) - eye).normalized();
                camera.get_or_insert(Camera { eye, target: eye + forward * *focus, fov: *fov, aperture: *aperture });
            }
        }
    }
    Ok((b.build(), camera.ok_or("the scene has no camera")?))
}

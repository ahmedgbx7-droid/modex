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
            Shading::Principled { metallic, roughness, transmission, ior, emission } => {
                Surface::Principled { metallic, roughness, transmission, ior, emission }
            }
        };
        b.material(Material { colour: m.colour, texture: m.texture.as_ref().map(|t| t.data.clone()), surface });
    }
    b.world = source.world;
    b.sun = source.sun.map(|(direction, strength)| (direction.normalized(), strength));
    let mut camera = None;
    for (i, object) in source.objects.iter().enumerate() {
        let point = |x, y, z| source.point(i, time, Vec3::new(x, y, z));
        match &object.kind {
            Kind::Empty => {}
            Kind::Mesh { material, .. } => {
                let tile = source.materials[*material].texture.as_ref().map(|t| t.tile);
                let mesh = if tile.is_some() { object.textured_mesh() } else { object.mesh() };
                let Some(mut mesh) = mesh else { continue };
                for v in &mut mesh.vertices {
                    let [x, y, z] = v.position;
                    let p = point(x, y, z);
                    let n = source.normal(i, time, Vec3::new(v.normal[0], v.normal[1], v.normal[2]));
                    v.position = [p.x, p.y, p.z];
                    v.normal = [n.x, n.y, n.z];
                    if let Some([su, sv]) = tile {
                        v.uv = [v.uv[0] * su, v.uv[1] * sv];
                    }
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
    for p in source.particles(time) {
        let mut mesh = engine_assets::mesh::sphere(p.radius, 6, 8);
        for v in &mut mesh.vertices {
            let [x, y, z] = v.position;
            v.position = [x + p.position.x, y + p.position.y, z + p.position.z];
        }
        b.add(&mesh, p.material as u32, Vec3::ZERO);
    }
    Ok((b.build(), camera.ok_or("the scene has no camera")?))
}

#[cfg(test)]
mod tests {
    #[test]
    fn textured_example_scene_shows_its_pattern() {
        let text = include_str!("../../../examples/scenes/textures.scene");
        let source = engine_scene::Scene::parse(text).unwrap();
        let render = |source: &engine_scene::Scene| {
            let (scene, camera) = super::from_scene(source, 0.0).unwrap();
            scene.render(&camera, 48, 36, 16)
        };
        let textured = render(&source);
        let mut plain = source.clone();
        plain.materials.iter_mut().for_each(|m| m.texture = None);
        let differ = textured.iter().zip(render(&plain)).filter(|(&a, b)| a.abs_diff(*b) > 12).count();
        assert!(differ > textured.len() / 10, "{differ}");
    }
}

//! Turns an imported model into a path-traceable scene. The file's camera and
//! lights are used; what it lacks is made up.

use crate::{Camera, Material, Scene, SceneBuilder, Surface};
use engine_assets::gltf::{LightKind, Model};
use engine_assets::mesh;
use engine_core::Vec3;

/// Lumens per watt, the constant Blender's glTF exporter converts with.
const EFFICACY: f32 = 683.0;
/// Radius of the glowing ball that stands for a point light.
const BULB: f32 = 0.1;
const PI: f32 = std::f32::consts::PI;

fn vec(v: [f32; 3]) -> Vec3 {
    Vec3::new(v[0], v[1], v[2])
}

pub fn from_model(model: &Model, aspect: f32) -> (Scene, Camera) {
    from_model_at(model, aspect, 0.0)
}

/// The model posed at `time` seconds of its skeletal animation.
pub fn from_model_at(model: &Model, aspect: f32, time: f32) -> (Scene, Camera) {
    let mut b = SceneBuilder::default();
    for part in &model.parts {
        let glows = part.emissive.iter().any(|&c| c > 0.0);
        let (colour, emission) = if glows {
            (vec(part.emissive), 1.0)
        } else {
            (Vec3::new(part.albedo[0], part.albedo[1], part.albedo[2]), 0.0)
        };
        // No highlight at all (index 1, fully rough) is a plain diffuse surface.
        let matte = !glows && part.ior <= 1.0 && part.roughness >= 1.0 && part.metallic <= 0.0 && part.transmission <= 0.0;
        let surface = if matte {
            Surface::Diffuse
        } else {
            Surface::Principled {
                metallic: part.metallic,
                roughness: part.roughness,
                transmission: part.transmission,
                ior: part.ior,
                emission,
            }
        };
        let texture = if glows { None } else { part.texture.clone() };
        let material = b.material(Material { colour, texture, surface });
        b.add(&model.deformed_mesh(part, time), material, Vec3::ZERO);
    }
    let (min, max) = (vec(model.min), vec(model.max));
    let centre = (min + max) * 0.5;
    let radius = ((max - min).length() * 0.5).max(1e-3);

    let bulb = mesh::sphere(BULB, 8, 12);
    for light in &model.lights {
        match light.kind {
            LightKind::Sun => {
                // The engine has one sun: the first wins. Its strength is irradiance / pi.
                let strength = vec(light.colour) * (light.intensity / EFFICACY / PI);
                b.sun.get_or_insert(((vec(light.direction) * -1.0).normalized(), strength));
            }
            LightKind::Point => {
                let radiance = light.intensity / EFFICACY / (PI * BULB * BULB);
                let surface = Surface::Principled { metallic: 0.0, roughness: 1.0, transmission: 0.0, ior: 1.5, emission: radiance };
                let material = b.material(Material { colour: vec(light.colour), texture: None, surface });
                b.add(&bulb, material, vec(light.position));
            }
        }
    }
    let lit = !model.lights.is_empty() || model.parts.iter().any(|p| p.emissive.iter().any(|&c| c > 0.0));
    if lit {
        let grey = Vec3::new(0.05, 0.05, 0.05);
        b.world = Some([grey, grey]);
    } else {
        b.world = Some([Vec3::new(0.35, 0.35, 0.38), Vec3::new(0.60, 0.70, 0.90)]);
        b.sun = Some((Vec3::new(0.5, 0.8, 0.6).normalized(), Vec3::new(1.0, 0.96, 0.9)));
    }

    let camera = match model.cameras.first() {
        Some(c) => {
            let eye = vec(c.eye);
            // Look as far as the model, so the focus distance is sensible.
            let reach = (centre - eye).length().max(1.0);
            Camera { eye, target: eye + vec(c.forward) * reach, fov: c.yfov.to_degrees(), aperture: 0.0 }
        }
        None => {
            let fov = 40.0f32;
            let half = (fov.to_radians() * 0.5).tan() * aspect.min(1.0);
            let distance = radius / half.atan().sin();
            Camera { eye: centre + Vec3::new(0.7, 0.5, 1.0).normalized() * distance, target: centre, fov, aperture: 0.0 }
        }
    };
    (b.build(), camera)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_model_gets_a_camera_and_light() {
        let obj = "v -1 -1 0\nv 1 -1 0\nv 1 1 0\nv -1 1 0\nf 1 2 3 4\n";
        let model = engine_assets::obj::parse(obj, None).unwrap();
        let (scene, camera) = from_model(&model, 1.0);
        let pixels = scene.render(&camera, 32, 32, 8);
        let centre = (16 * 32 + 16) * (pixels.len() / (32 * 32));
        assert!(pixels[centre] > 40, "{}", pixels[centre]);
    }
}

//! Render one still frame offscreen: `cube [out.ppm] [width] [height]`.
use engine_assets::{mesh, scene, texture};
use engine_core::{EntityId, Quat, Scene, SceneObject, Transform, Vec3};
use engine_render::*;
use std::io::Write;

fn convert(m: mesh::MeshData) -> Mesh {
    let vertices = m.vertices.iter().map(|v| Vertex { position: v.position, normal: v.normal, uv: v.uv }).collect();
    Mesh { vertices, indices: m.indices, radius: 0.0 }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap_or_else(|| "cube.ppm".into());
    let width: u32 = args.next().map_or(Ok(640), |s| s.parse())?;
    let height: u32 = args.next().map_or(Ok(360), |s| s.parse())?;
    let mut r = GlesRenderer::with_pbuffer(width, height)?;

    let v = Vec3::new;
    r.set_mesh(1, convert(mesh::cuboid(v(0.5, 0.5, 0.5))));
    r.set_mesh(2, convert(mesh::gem(0.6)));
    r.set_mesh(3, convert(mesh::torus(0.55, 0.14, 16, 48)));
    for (id, t) in [(1, texture::grass(256)), (2, texture::wood(256))] {
        r.set_texture(id, Texture { width: t.width, height: t.height, rgba: t.rgba });
    }
    r.set_material(1, Material { albedo: [1.0; 4], albedo_texture: 1, roughness: 0.9, ..Default::default() });
    r.set_material(2, Material { albedo: [1.0; 4], albedo_texture: 2, roughness: 0.6, ..Default::default() });
    for (id, m) in [(3, scene::GOLD), (4, scene::SILVER)] {
        r.set_material(id, Material { albedo: m.albedo, metallic: m.metallic, roughness: m.roughness, ..Default::default() });
    }
    let sun = scene::soft_sun();
    let [cr, cg, cb] = sun.colour;
    r.set_light(DirectionalLight { direction: sun.direction * -1.0, color: v(cr, cg, cb), intensity: sun.intensity });
    let [ar, ag, ab] = sun.ambient;
    r.set_ambient(AmbientLight { color: v(ar, ag, ab), intensity: 1.0 });

    let object = |mesh, material, position, rotation, scale| SceneObject {
        id: EntityId(0),
        mesh,
        material,
        transform: Transform { position, rotation, scale },
    };
    let turn = Quat::from_axis_angle(v(0.0, 1.0, 0.0), 0.6);
    let tilt = Quat::from_axis_angle(v(1.0, 0.0, 0.0), 1.2);
    let one = v(1.0, 1.0, 1.0);
    let world = Scene {
        objects: vec![
            object(1, 1, v(0.0, -0.1, 0.0), Quat::IDENTITY, v(14.0, 0.2, 14.0)),
            object(1, 2, v(0.0, 0.6, 0.0), turn, v(1.2, 1.2, 1.2)),
            object(2, 3, v(-1.8, 0.8, 0.4), turn, one),
            object(3, 4, v(1.8, 0.7, 0.4), tilt, one),
        ],
    };
    let frame = scene::Turntable { target: v(0.0, 0.5, 0.0), distance: 5.0, height: 2.0, frames_per_turn: 120 }.frame(6);
    let camera = Camera { position: frame.position, forward: frame.forward, fov_y_radians: 0.75, near: 0.1, far: 100.0 };
    r.begin_frame(&camera)?;
    r.submit_scene(&world)?;
    r.end_frame()?;
    let mut rgb = vec![0; (width * height * 3) as usize];
    r.read_rgb_frame(width, height, &mut rgb)?;
    let mut file = std::fs::File::create(&path)?;
    write!(file, "P6\n{width} {height}\n255\n")?;
    file.write_all(&rgb)?;
    println!("wrote {path}");
    Ok(())
}

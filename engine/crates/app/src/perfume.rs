//! Procedural 3D perfume product scene: table, floor and bottle.
use super::Show;
use engine_assets::mesh::{cuboid, MeshData, Vertex};
use engine_assets::texture;
use engine_core::Vec3;
use std::f32::consts::TAU;

fn cylinder(radius: f32, half_height: f32, slices: u32) -> MeshData {
    let slices = slices.max(12);
    let mut m = MeshData::default();
    for y in [-half_height, half_height] {
        for i in 0..=slices {
            let a = i as f32 / slices as f32 * TAU;
            let (s, c) = a.sin_cos();
            m.vertices.push(Vertex { position: [c * radius, y, s * radius], normal: [c, 0.0, s], uv: [i as f32 / slices as f32, if y < 0.0 { 0.0 } else { 1.0 }] });
        }
    }
    for i in 0..slices {
        let a = i; let b = i + 1; let row = slices + 1;
        m.indices.extend([a, b, row + b, a, row + b, row + a]);
    }
    let bottom = m.vertices.len() as u32;
    m.vertices.push(Vertex { position: [0.0, -half_height, 0.0], normal: [0.0, -1.0, 0.0], uv: [0.5, 0.5] });
    let top = m.vertices.len() as u32;
    m.vertices.push(Vertex { position: [0.0, half_height, 0.0], normal: [0.0, 1.0, 0.0], uv: [0.5, 0.5] });
    for i in 0..slices {
        let a = i; let b = i + 1; let row = slices + 1;
        m.indices.extend([bottom, b, a, top, row + a, row + b]);
    }
    m
}

pub(super) fn build(show: &mut Show) {
    let floor = show.material(texture::wood(512), [0.82, 0.72, 0.58, 1.0], 0.0, 0.5);
    let wood = show.material(texture::wood(256), [0.72, 0.43, 0.22, 1.0], 0.0, 0.34);
    let edge = show.material(texture::wood(256), [0.42, 0.20, 0.09, 1.0], 0.0, 0.42);
    let glass = show.material(texture::metal(128), [0.92, 0.55, 0.12, 0.78], 0.05, 0.12);
    let liquid = show.material(texture::gold(128), [0.92, 0.42, 0.06, 1.0], 0.0, 0.22);
    let brass = show.material(texture::gold(128), [0.95, 0.62, 0.16, 1.0], 0.85, 0.2);
    let label = show.material(texture::atlas([[82, 42, 18]; 6]), [0.85, 0.62, 0.25, 1.0], 0.35, 0.28);
    show.ground(floor);

    // Wooden table: top, apron and four legs.
    let top = show.mesh(cuboid(Vec3::new(1.45, 0.10, 0.82)));
    show.prop(1100, top, wood, Vec3::new(0.0, 1.42, 0.0));
    let apron = show.mesh(cuboid(Vec3::new(1.25, 0.18, 0.065)));
    show.prop(1101, apron, edge, Vec3::new(0.0, 1.18, -0.70));
    show.prop(1102, apron, edge, Vec3::new(0.0, 1.18, 0.70));
    let side = show.mesh(cuboid(Vec3::new(0.065, 0.18, 0.62)));
    show.prop(1103, side, edge, Vec3::new(-1.25, 1.18, 0.0));
    show.prop(1104, side, edge, Vec3::new(1.25, 1.18, 0.0));
    let leg = show.mesh(cuboid(Vec3::new(0.10, 0.62, 0.10)));
    for (id, x, z) in [(1110, -1.12, -0.58), (1111, 1.12, -0.58), (1112, -1.12, 0.58), (1113, 1.12, 0.58)] {
        show.prop(id, leg, wood, Vec3::new(x, 0.62, z));
    }

    // Bottle body, inner liquid, shoulder/neck, cap and raised front label.
    let body = show.mesh(cuboid(Vec3::new(0.34, 0.39, 0.24)));
    show.prop(1120, body, glass, Vec3::new(0.0, 1.91, 0.0));
    let fill = show.mesh(cuboid(Vec3::new(0.285, 0.29, 0.19)));
    show.prop(1121, fill, liquid, Vec3::new(0.0, 1.82, 0.0));
    let shoulder = show.mesh(cuboid(Vec3::new(0.25, 0.09, 0.19)));
    show.prop(1122, shoulder, glass, Vec3::new(0.0, 2.34, 0.0));
    let neck = show.mesh(cylinder(0.14, 0.10, 24));
    show.prop(1123, neck, brass, Vec3::new(0.0, 2.53, 0.0));
    let cap = show.mesh(cylinder(0.18, 0.18, 32));
    show.prop(1124, cap, brass, Vec3::new(0.0, 2.81, 0.0));
    let cap_ring = show.mesh(cylinder(0.20, 0.025, 32));
    show.prop(1125, cap_ring, brass, Vec3::new(0.0, 2.62, 0.0));
    let plate = show.mesh(cuboid(Vec3::new(0.23, 0.15, 0.012)));
    show.prop(1126, plate, label, Vec3::new(0.0, 1.93, 0.245));
}

//! Procedural 3D perfume product scene: studio backdrop, table and bottle.
use super::{Show, GROUND};
use engine_assets::mesh::{lathe, rounded_box};
use engine_assets::texture;
use engine_core::Vec3;

const TABLE_TOP: f32 = 1.52;

/// Upright cylinder with rounded rims.
fn disc(radius: f32, half_height: f32, bevel: f32) -> engine_assets::mesh::MeshData {
    let (r, h, b) = (radius, half_height, bevel.min(half_height).min(radius));
    let d = b * 0.29;
    lathe(
        &[
            (0.0, -h),
            (r - b, -h),
            (r - d, -h + d),
            (r, -h + b),
            (r, h - b),
            (r - d, h - d),
            (r - b, h),
            (0.0, h),
        ],
        48,
    )
}

pub(super) fn build(show: &mut Show) {
    let white = || texture::atlas([[255; 3]; 6]);
    let floor = show.material(texture::planks(512), [0.6, 0.52, 0.46, 1.0], 0.0, 0.45);
    let backdrop = show.material(texture::gradient([214, 186, 160], [92, 70, 72]), [1.0; 4], 0.0, 1.0);
    let wood = show.material(texture::wood(512), [0.72, 0.5, 0.34, 1.0], 0.0, 0.3);
    let edge = show.material(texture::wood(256), [0.4, 0.24, 0.14, 1.0], 0.0, 0.42);
    let stone = show.material(white(), [0.025, 0.022, 0.022, 1.0], 0.0, 0.18);
    let glass = show.material(white(), [0.95, 0.82, 0.68, 1.0], 0.0, 0.05);
    let liquid = show.material(white(), [0.86, 0.3, 0.05, 1.0], 0.15, 0.12);
    let brass = show.material(texture::gold(128), [0.95, 0.7, 0.28, 1.0], 0.9, 0.18);
    let label = show.material(white(), [0.82, 0.74, 0.6, 1.0], 0.0, 0.6);
    show.materials[glass as usize].transmission = 0.85;
    show.ground(floor);

    // Studio wall all around the turning camera, facing inward.
    let wall = show.mesh(lathe(&[(8.0, 7.0), (8.0, 3.5), (8.0, 1.6), (8.0, 0.0)], 64));
    show.prop(GROUND + 90, wall, backdrop, Vec3::ZERO);

    // Wooden table: rounded top, apron and four legs.
    let top = show.mesh(rounded_box(Vec3::new(1.45, 0.10, 0.82), 0.045, 4));
    show.prop(1100, top, wood, Vec3::new(0.0, 1.42, 0.0));
    let apron = show.mesh(rounded_box(Vec3::new(1.25, 0.11, 0.05), 0.015, 2));
    show.prop(1101, apron, edge, Vec3::new(0.0, 1.21, -0.66));
    show.prop(1102, apron, edge, Vec3::new(0.0, 1.21, 0.66));
    let side = show.mesh(rounded_box(Vec3::new(0.05, 0.11, 0.62), 0.015, 2));
    show.prop(1103, side, edge, Vec3::new(-1.22, 1.21, 0.0));
    show.prop(1104, side, edge, Vec3::new(1.22, 1.21, 0.0));
    let leg = show.mesh(rounded_box(Vec3::new(0.085, 0.66, 0.085), 0.03, 3));
    for (id, x, z) in [(1110, -1.22, -0.64), (1111, 1.22, -0.64), (1112, -1.22, 0.64), (1113, 1.22, 0.64)] {
        show.prop(id, leg, wood, Vec3::new(x, 0.66, z));
    }

    // Stone coaster under the bottle.
    let coaster = show.mesh(disc(0.52, 0.02, 0.012));
    show.prop(1119, coaster, stone, Vec3::new(0.0, TABLE_TOP + 0.02, 0.0));
    let base = TABLE_TOP + 0.04;

    // Opaque insides first: the renderer blends glass over what is already drawn.
    let fill = show.mesh(rounded_box(Vec3::new(0.295, 0.27, 0.15), 0.07, 5));
    show.prop(1121, fill, liquid, Vec3::new(0.0, base + 0.325, 0.0));
    let tube = show.mesh(disc(0.012, 0.14, 0.004));
    show.prop(1123, tube, brass, Vec3::new(0.0, base + 0.72, 0.0));

    // Glass body and shoulder.
    let body = show.mesh(rounded_box(Vec3::new(0.34, 0.40, 0.20), 0.11, 7));
    show.prop(1120, body, glass, Vec3::new(0.0, base + 0.40, 0.0));
    let shoulder = show.mesh(lathe(&[(0.17, 0.0), (0.155, 0.035), (0.115, 0.065), (0.095, 0.11)], 48));
    show.prop(1122, shoulder, glass, Vec3::new(0.0, base + 0.79, 0.0));

    // Brass collar and cap.
    let collar = show.mesh(disc(0.13, 0.04, 0.012));
    show.prop(1125, collar, brass, Vec3::new(0.0, base + 0.93, 0.0));
    let cap = show.mesh(disc(0.19, 0.15, 0.045));
    show.prop(1124, cap, brass, Vec3::new(0.0, base + 1.12, 0.0));

    // Label with a brass frame, on the front face.
    let frame = show.mesh(rounded_box(Vec3::new(0.215, 0.145, 0.006), 0.004, 1));
    show.prop(1126, frame, brass, Vec3::new(0.0, base + 0.40, 0.201));
    let plate = show.mesh(rounded_box(Vec3::new(0.195, 0.125, 0.006), 0.004, 1));
    show.prop(1127, plate, label, Vec3::new(0.0, base + 0.40, 0.206));
}

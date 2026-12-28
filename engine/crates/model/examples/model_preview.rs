//! Back: a cube after inset and extrude, and its subdivision.
//! Front: bevel, loop cut, and an unwrapped cube wearing a UV checker.
//! Usage: model_preview [out.png] [width] [height] [samples]
use engine_assets::mesh::rounded_box;
use engine_assets::texture::TextureData;
use engine_core::Vec3;
use engine_model::{Boolean, Edge, Mesh};
use engine_pathtrace::{png, Camera, Light, Material, SceneBuilder, Surface};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args.get(1).cloned().unwrap_or_else(|| "model.png".into());
    let number = |i: usize, default: u32| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(default).max(1);
    let (width, height, samples) = (number(2, 540), number(3, 405), number(4, 64));
    let v = Vec3::new;

    let mut cage = Mesh::cube(v(0.45, 0.45, 0.45));
    cage.inset(2, 0.12).expect("inset");
    cage.extrude(2, 0.6).expect("extrude");

    let mut b = SceneBuilder::default();
    let floor = b.material(Material { colour: v(0.5, 0.45, 0.4), texture: None, surface: Surface::Diffuse });
    let red = b.material(Material { colour: v(0.6, 0.05, 0.03), texture: None, surface: Surface::Diffuse });
    let gold = b.material(Material { colour: v(0.92, 0.68, 0.3), texture: None, surface: Surface::Metal { roughness: 0.2 } });
    b.add(&rounded_box(v(4.0, 0.1, 3.0), 0.02, 1), floor, v(0.0, -0.1, 0.0));
    b.add(&cage.to_mesh_data(false), red, v(-0.75, 0.45, 0.0));
    b.add(&cage.subdivide(3).to_mesh_data(true), gold, v(0.75, 0.45, 0.0));

    let mut bevelled = Mesh::cube(v(0.4, 0.4, 0.4));
    let edges = bevelled.edges();
    bevelled.bevel(&edges, 0.1).expect("bevel");
    b.add(&bevelled.to_mesh_data(false), gold, v(-1.25, 0.4, 1.3));

    // Cut a ring around the middle and pull it out so the cut shows.
    let mut cut = Mesh::cube(v(0.3, 0.45, 0.3));
    let ring = cut.loop_cut(Edge::new(0, 3), 0.5).expect("loop cut");
    for i in cut.select_edges(&ring).vertices {
        let p = &mut cut.vertices[i as usize];
        p.x *= 1.6;
        p.z *= 1.6;
    }
    b.add(&cut.to_mesh_data(false), red, v(0.0, 0.45, 1.3));

    let mut boxed = Mesh::cube(v(0.4, 0.4, 0.4));
    boxed.unwrap_uv(66.0, &[]);
    let size = 256u32;
    let mut rgba = Vec::new();
    for y in 0..size {
        for x in 0..size {
            let dark = (x / 8 + y / 8) % 2 == 0;
            let (r, g) = ((x * 255 / size) as u8, (y * 255 / size) as u8);
            rgba.extend(if dark { [40, 40, 40, 255] } else { [r.max(90), g.max(90), 200, 255] });
        }
    }
    let checker = TextureData { width: size, height: size, rgba };
    let checked = b.material(Material { colour: v(1.0, 1.0, 1.0), texture: Some(checker), surface: Surface::Diffuse });
    b.add(&boxed.to_mesh_data(false), checked, v(1.25, 0.4, 1.3));

    // Back row: a ball cut from a cube, then smooth, displace and decimate.
    let ball = Mesh::uv_sphere(0.56, 16, 24);
    let cut = Mesh::cube(v(0.45, 0.45, 0.45)).boolean(&ball, Boolean::Difference).expect("boolean");
    b.add(&cut.to_mesh_data(false), red, v(-1.9, 0.45, -1.4));
    let soft = Mesh::cube(v(0.45, 0.45, 0.45)).subdivide(2).smooth(0.5, 3);
    b.add(&soft.to_mesh_data(true), gold, v(-0.65, 0.45, -1.4));
    let rough = Mesh::uv_sphere(0.45, 48, 64).displace(0.07, 7.0);
    b.add(&rough.to_mesh_data(true), red, v(0.65, 0.45, -1.4));
    let low = Mesh::uv_sphere(0.45, 24, 32).decimate(0.15);
    b.add(&low.to_mesh_data(false), gold, v(1.9, 0.45, -1.4));

    b.lights.push(Light { corner: v(-2.4, 2.6, 0.4), u: v(0.9, 0.5, 0.9), v: v(0.0, -0.2, 1.0), emission: v(9.0, 8.2, 7.2) });
    b.lights.push(Light { corner: v(-0.8, 3.0, 0.8), u: v(1.6, 0.0, 0.0), v: v(0.0, 0.0, 0.9), emission: v(3.0, 2.9, 2.8) });

    let scene = b.build();
    let camera = Camera { eye: v(0.9, 3.0, 5.6), target: v(0.0, 0.45, 0.5), fov: 34.0, aperture: 0.0 };
    let rgb = scene.render(&camera, width, height, samples);
    if let Err(error) = std::fs::write(&out, png::encode(width, height, &rgb)) {
        eprintln!("{out}: {error}");
        std::process::exit(1);
    }
    println!("{out}: {width}x{height}, {samples} spp, {} triangles", scene.triangles());
}

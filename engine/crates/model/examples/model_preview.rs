//! Cube after inset, extrude and subdivide, next to its control cage.
//! Usage: model_preview [out.png] [width] [height] [samples]
use engine_assets::mesh::rounded_box;
use engine_core::Vec3;
use engine_model::Mesh;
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
    b.lights.push(Light { corner: v(-2.4, 2.6, 0.4), u: v(0.9, 0.5, 0.9), v: v(0.0, -0.2, 1.0), emission: v(9.0, 8.2, 7.2) });
    b.lights.push(Light { corner: v(-0.8, 3.0, 0.8), u: v(1.6, 0.0, 0.0), v: v(0.0, 0.0, 0.9), emission: v(3.0, 2.9, 2.8) });

    let scene = b.build();
    let camera = Camera { eye: v(1.0, 2.1, 4.2), target: v(0.0, 0.6, 0.0), fov: 32.0, aperture: 0.0 };
    let rgb = scene.render(&camera, width, height, samples);
    if let Err(error) = std::fs::write(&out, png::encode(width, height, &rgb)) {
        eprintln!("{out}: {error}");
        std::process::exit(1);
    }
    println!("{out}: {width}x{height}, {samples} spp, {} triangles", scene.triangles());
}

//! Glass perfume bottle test render.
//! Usage: pathtrace [out.png] [width] [height] [samples]
//!        pathtrace file.scene out.png [width] [height] [samples] [seconds]
use engine_assets::mesh::{lathe, rounded_box, MeshData};
use engine_assets::texture;
use engine_core::Vec3;
use engine_pathtrace::{png, Camera, Light, Material, SceneBuilder, Surface};

fn disc(radius: f32, half: f32, bevel: f32) -> MeshData {
    let (r, h, b) = (radius, half, bevel);
    let d = b * 0.29;
    lathe(&[(0.0, -h), (r - b, -h), (r - d, -h + d), (r, -h + b), (r, h - b), (r - d, h - d), (r - b, h), (0.0, h)], 64)
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn render_file(args: &[String]) -> Result<(), String> {
    let path = &args[1];
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let out = args.get(2).map_or("render.png", String::as_str);
    let number = |i: usize, default: u32| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(default).max(1);
    let (width, height, samples) = (number(3, 540), number(4, 405), number(5, 64));
    let time = args.get(6).and_then(|a| a.parse().ok()).unwrap_or(0.0);
    let (scene, camera) = engine_pathtrace::from_scene(&engine_scene::Scene::parse_in(&text, std::path::Path::new(path).parent())?, time)?;
    let rgb = scene.render(&camera, width, height, samples);
    std::fs::write(out, png::encode(width, height, &rgb)).map_err(|e| format!("{out}: {e}"))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a.ends_with(".scene")) {
        if let Err(error) = render_file(&args) {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    let number = |i: usize, default: u32| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(default);
    let out = args.get(1).cloned().unwrap_or_else(|| "perfume.png".into());
    let (width, height, samples) = (number(2, 540).max(1), number(3, 675).max(1), number(4, 64).max(1));

    let mut b = SceneBuilder::default();
    let mut add = |b: &mut SceneBuilder, colour: Vec3, surface: Surface, texture| {
        b.material(Material { colour, texture, surface })
    };
    let wood = add(&mut b, v(0.9, 0.75, 0.65), Surface::Diffuse, Some(texture::wood(512)));
    let wall = add(&mut b, v(0.42, 0.30, 0.25), Surface::Diffuse, None);
    let stone = add(&mut b, v(0.03, 0.027, 0.027), Surface::Metal { roughness: 0.12 }, None);
    let brass = add(&mut b, v(0.92, 0.68, 0.30), Surface::Metal { roughness: 0.18 }, None);
    let paper = add(&mut b, v(0.75, 0.66, 0.50), Surface::Diffuse, None);
    let white = v(0.99, 0.99, 0.99);
    let glass = add(&mut b, white, Surface::Dielectric { ior: 1.52, priority: 1, absorb: v(0.08, 0.04, 0.06) }, None);
    let air = add(&mut b, v(1.0, 1.0, 1.0), Surface::Dielectric { ior: 1.0, priority: 2, absorb: Vec3::ZERO }, None);
    let liquid = add(&mut b, v(1.0, 1.0, 1.0), Surface::Dielectric { ior: 1.36, priority: 3, absorb: v(0.25, 1.5, 4.0) }, None);

    // Table and studio wall; the bottle stands on y = 0.
    b.add(&rounded_box(v(2.2, 0.10, 1.3), 0.04, 4), wood, v(0.0, -0.14, 0.0));
    b.add(&rounded_box(v(7.0, 5.0, 0.1), 0.02, 1), wall, v(0.0, 1.0, -2.6));
    b.add(&disc(0.55, 0.02, 0.012), stone, v(0.0, -0.02, 0.0));

    // Thick-walled glass body with a heavy base, an air cavity and the liquid.
    b.add(&rounded_box(v(0.34, 0.40, 0.20), 0.11, 10), glass, v(0.0, 0.401, 0.0));
    b.add(&rounded_box(v(0.28, 0.30, 0.14), 0.07, 8), air, v(0.0, 0.43, 0.0));
    b.add(&rounded_box(v(0.282, 0.21, 0.142), 0.07, 8), liquid, v(0.0, 0.338, 0.0));
    let neck = lathe(&[(0.0, 0.0), (0.17, 0.0), (0.155, 0.035), (0.115, 0.065), (0.095, 0.11), (0.0, 0.11)], 64);
    b.add(&neck, glass, v(0.0, 0.79, 0.0));

    // Pump tube, collar, cap and label.
    b.add(&disc(0.012, 0.33, 0.004), paper, v(0.0, 0.50, 0.0));
    b.add(&disc(0.13, 0.04, 0.012), brass, v(0.0, 0.93, 0.0));
    b.add(&disc(0.19, 0.15, 0.045), brass, v(0.0, 1.12, 0.0));
    b.add(&rounded_box(v(0.19, 0.115, 0.004), 0.003, 1), brass, v(0.0, 0.40, 0.204));
    b.add(&rounded_box(v(0.175, 0.10, 0.004), 0.003, 1), paper, v(0.0, 0.40, 0.208));

    // Key light above left, rim strip behind right, soft fill in front.
    b.lights.push(Light { corner: v(-2.4, 2.6, 0.4), u: v(0.9, 0.5, 0.9), v: v(0.0, -0.2, 1.0), emission: v(9.0, 8.2, 7.2) });
    b.lights.push(Light { corner: v(1.5, 0.2, -1.4), u: v(0.0, 2.0, 0.0), v: v(0.3, 0.0, 0.25), emission: v(3.0, 3.6, 4.6) });
    b.lights.push(Light { corner: v(-0.8, 3.0, 0.8), u: v(1.6, 0.0, 0.0), v: v(0.0, 0.0, 0.9), emission: v(2.0, 1.9, 1.8) });

    let scene = b.build();
    let camera = Camera { eye: v(0.9, 1.25, 3.6), target: v(0.0, 0.58, 0.0), fov: 27.0, aperture: 0.025 };
    let start = std::time::Instant::now();
    let rgb = scene.render(&camera, width, height, samples);
    let seconds = start.elapsed().as_secs_f32();
    if let Err(error) = std::fs::write(&out, png::encode(width, height, &rgb)) {
        eprintln!("{out}: {error}");
        std::process::exit(1);
    }
    println!("{out}: {width}x{height}, {samples} spp, {} triangles, {seconds:.1} s", scene.triangles());
}

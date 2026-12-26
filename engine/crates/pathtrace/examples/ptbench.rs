//! Fixed heavy scene: prints build time, render time and Mrays/s.
//! `ptbench [out.png]`. Do not change the scene, or numbers stop comparing.
use engine_assets::mesh::sphere;
use engine_core::Vec3;
use engine_pathtrace::{png, Camera, Light, Material, SceneBuilder, Surface, Tonemap};
use std::time::Instant;

fn main() {
    let (width, height, samples) = (640, 480, 16);
    let mut b = SceneBuilder::default();
    let surfaces = [
        Surface::Diffuse,
        Surface::Metal { roughness: 0.15 },
        Surface::Dielectric { ior: 1.5, priority: 1, absorb: Vec3::ZERO },
        Surface::Diffuse,
    ];
    let materials: Vec<u32> = surfaces
        .iter()
        .enumerate()
        .map(|(i, &surface)| {
            let t = i as f32 / 3.0;
            let colour = Vec3::new(0.9 - 0.6 * t, 0.7, 0.3 + 0.6 * t);
            b.material(Material { colour, texture: None, surface })
        })
        .collect();
    let ball = sphere(0.42, 32, 48);
    let floor = sphere(200.0, 96, 128);
    b.add(&floor, materials[0], Vec3::new(0.0, -200.5, 0.0));
    for x in 0..12 {
        for z in 0..12 {
            let at = Vec3::new(x as f32 - 5.5, 0.0, z as f32 - 5.5);
            b.add(&ball, materials[(x + z * 3) % materials.len()], at);
        }
    }
    // A lamp that glows downwards, and a low sun.
    b.lights.push(Light {
        corner: Vec3::new(-1.0, 4.0, -1.0),
        u: Vec3::new(2.0, 0.0, 0.0),
        v: Vec3::new(0.0, 0.0, 2.0),
        emission: Vec3::new(9.0, 8.5, 8.0),
    });
    b.sun = Some((Vec3::new(0.4, 0.7, 0.5).normalized(), Vec3::new(1.5, 1.4, 1.2)));
    let start = Instant::now();
    let mut scene = b.build();
    let build = start.elapsed().as_secs_f64();
    let camera = Camera { eye: Vec3::new(7.0, 5.0, 9.0), target: Vec3::ZERO, fov: 45.0, aperture: 0.0 };
    let start = Instant::now();
    let film = scene.render_film(&camera, width, height, samples);
    let (image, rays) = (film.to_rgb8(scene.tonemap), film.rays);
    let seconds = start.elapsed().as_secs_f64();
    println!(
        "ptbench: {} triangles, build {build:.3} s, {width}x{height} {samples} spp in {seconds:.3} s, {rays} rays, {:.3} Mrays/s",
        scene.triangles(),
        rays as f64 / seconds / 1e6
    );
    if let Some(path) = std::env::args().nth(1) {
        std::fs::write(&path, png::encode(width, height, &image)).expect("write image");
        // Same scene again with adaptive sampling, shown with AgX.
        scene.noise = 0.03;
        let start = Instant::now();
        let film = scene.render_film(&camera, width, height, samples * 4);
        println!(
            "adaptive: up to {} spp, mean {:.1} spp in {:.3} s",
            samples * 4,
            film.samples as f64 / f64::from(width * height),
            start.elapsed().as_secs_f64()
        );
        let stem = path.trim_end_matches(".png");
        let agx = png::encode(width, height, &film.to_rgb8(Tonemap::Agx));
        std::fs::write(format!("{stem}-agx.png"), agx).expect("write image");
        std::fs::write(format!("{stem}.hdr"), film.to_hdr()).expect("write image");
    }
}

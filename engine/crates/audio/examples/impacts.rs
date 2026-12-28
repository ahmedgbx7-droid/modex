//! `cargo run -p engine-audio --example impacts -- out.wav`: a ball hitting wood, metal, glass, stone.
use engine_audio::{wav, render, Body, Impact, Listener, Material};

fn main() -> std::io::Result<()> {
    let path = std::env::args().nth(1).unwrap_or_else(|| "impacts.wav".into());
    let ball = Body { material: Material::Rubber, size: 0.25 };
    let targets = [Material::Wood, Material::Metal, Material::Glass, Material::Stone];
    let mut hits = Vec::new();
    for (i, &material) in targets.iter().enumerate() {
        let target = Body { material, size: 0.4 };
        // Three bounces, each softer and sooner.
        for (dt, speed) in [(0.0, 4.5), (0.45, 2.4), (0.72, 1.1)] {
            let position = [i as f32 - 1.5, 0.0, 0.0];
            hits.push(Impact { time_s: i as f32 * 1.6 + dt, position, normal_speed: speed, a: ball, b: target });
        }
    }
    let ears = Listener { position: [0.0, 0.5, 3.0], right: [1.0, 0.0, 0.0] };
    let frames = render(&hits, &ears, 7.0);
    std::fs::write(path, wav::encode(&wav::pcm(&frames)))
}

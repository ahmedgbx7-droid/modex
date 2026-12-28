//! `cargo run -p engine-audio --example impacts -- out.wav`: a ball hitting wood, metal, glass, stone.
use engine_audio::{render, Body, Impact, Listener, Material, SAMPLE_RATE};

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
    let data = frames.len() as u32 * 4;
    let mut w = Vec::with_capacity(data as usize + 44);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    w.extend_from_slice(&(SAMPLE_RATE * 4).to_le_bytes());
    w.extend_from_slice(&4u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    for frame in frames {
        for s in frame {
            w.extend_from_slice(&((s * 32767.0) as i16).to_le_bytes());
        }
    }
    std::fs::write(path, w)
}

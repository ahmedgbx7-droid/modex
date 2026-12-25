//! render-scene file.scene out.png|out.mp4 [--size WxH] [--spp N] [--time S]
//!              [--fps N] [--seconds S] [--qp N]
//! A .mp4 output animates the keyframes; its length defaults to the last key.
use engine_pathtrace::{from_scene, png};
use engine_scene::Scene;
use engine_video::Encoder;
use std::path::Path;

fn run(args: &[String]) -> Result<(), String> {
    const USAGE: &str = "usage: render-scene file.scene out.png|out.mp4 [--size WxH] [--spp N] [--time S] [--fps N] [--seconds S] [--qp N]";
    let (input, output) = match args {
        [a, b, ..] => (a, b),
        _ => return Err(USAGE.into()),
    };
    let (mut width, mut height, mut spp, mut fps, mut qp) = (640u32, 360u32, 32u32, 24u32, 24u32);
    let (mut time, mut seconds) = (0.0f32, None);
    for pair in args[2..].chunks(2) {
        let [flag, value] = pair else { return Err(USAGE.into()) };
        let bad = || format!("bad value for {flag}: {value}");
        match flag.as_str() {
            "--size" => {
                let (w, h) = value.split_once('x').ok_or_else(bad)?;
                width = w.parse().map_err(|_| bad())?;
                height = h.parse().map_err(|_| bad())?;
            }
            "--spp" => spp = value.parse().map_err(|_| bad())?,
            "--fps" => fps = value.parse().map_err(|_| bad())?,
            "--qp" => qp = value.parse().map_err(|_| bad())?,
            "--time" => time = value.parse().map_err(|_| bad())?,
            "--seconds" => seconds = Some(value.parse::<f32>().map_err(|_| bad())?),
            _ => return Err(USAGE.into()),
        }
    }
    if width == 0 || height == 0 || width > 4096 || height > 4096 || spp == 0 {
        return Err("size must be 1 to 4096 and spp at least 1".into());
    }
    let text = std::fs::read_to_string(input).map_err(|e| format!("{input}: {e}"))?;
    let scene = Scene::parse_in(&text, Some(Path::new(input).parent().unwrap_or(Path::new("."))))?;
    let frame = |t: f32| -> Result<Vec<u8>, String> {
        let (traced, camera) = from_scene(&scene, t)?;
        Ok(traced.render(&camera, width, height, spp))
    };
    let data = if output.ends_with(".png") {
        png::encode(width, height, &frame(time)?)
    } else if output.ends_with(".mp4") {
        let mut encoder = Encoder::new(width, height, fps, qp)?;
        let last = scene.objects.iter().flat_map(|o| &o.keys).map(|k| k.time).fold(0.0, f32::max);
        let length = seconds.unwrap_or(last);
        if !(length > 0.0 && length <= 600.0) {
            return Err("nothing to animate: add keys or --seconds (up to 600)".into());
        }
        let count = (length * fps as f32).round().max(1.0) as u32;
        for i in 0..count {
            encoder.add_frame(&frame(i as f32 / fps as f32)?)?;
            eprint!("\rframe {}/{count}", i + 1);
        }
        eprintln!();
        encoder.finish()?
    } else {
        return Err("output must end in .png or .mp4".into());
    };
    std::fs::write(output, &data).map_err(|e| format!("{output}: {e}"))?;
    println!("{output}: {width}x{height}, {} bytes", data.len());
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(error) = run(&args) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

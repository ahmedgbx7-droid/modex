//! render-scene file.scene out.png|out.mp4 [--size WxH] [--spp N] [--time S]
//!              [--fps N] [--seconds S] [--qp N] [--denoise 1|2|3] [--audio f.wav]
//! An output of .glb or .obj exports the scene instead of rendering it.
//! The input may also be a .glb, .gltf or .obj model.
//! A .mp4 output animates the keyframes; its length defaults to the last key.
use engine_assets::{gltf, obj};
use engine_audio::{add_scrapes, render, wav, Listener};
use engine_pathtrace::{from_scene, import, png};
use engine_scene::{export, Scene};
use engine_video::Encoder;
use std::path::Path;

fn save(scene: &Scene, output: &Path, binary: bool) -> Result<(), String> {
    let write = |path: &Path, data: &[u8]| std::fs::write(path, data).map_err(|e| format!("{}: {e}", path.display()));
    if binary {
        write(output, &export::to_glb(scene))?;
    } else {
        let stem = output.file_stem().and_then(|s| s.to_str()).unwrap_or("scene");
        let files = export::to_obj(scene, stem);
        write(output, files.obj.as_bytes())?;
        // The OBJ names its library without spaces.
        let library = stem.replace(char::is_whitespace, "_");
        write(&output.with_file_name(format!("{library}.mtl")), files.mtl.as_bytes())?;
        for (name, data) in &files.images {
            write(&output.with_file_name(name), data)?;
        }
    }
    println!("{}: exported", output.display());
    Ok(())
}

/// Heard from the scene camera, as it stands on the first frame.
fn soundtrack(scene: &Scene, seconds: f32) -> Result<Vec<i16>, String> {
    let (_, camera) = from_scene(scene, 0.0)?;
    let (eye, target) = (camera.eye, camera.target);
    let (x, z) = (target.x - eye.x, target.z - eye.z);
    let flat = (x * x + z * z).sqrt();
    let right = if flat > 1e-4 { [-z / flat, 0.0, x / flat] } else { [1.0, 0.0, 0.0] };
    let listener = Listener { position: [eye.x, eye.y, eye.z], right };
    let mut samples = render(&scene.impacts, &listener, seconds);
    add_scrapes(&mut samples, &scene.scrapes, &listener);
    Ok(wav::pcm(&samples))
}

fn run(args: &[String]) -> Result<(), String> {
    const USAGE: &str = "usage: render-scene file.scene out.png|out.mp4 [--size WxH] [--spp N] [--time S] [--fps N] [--seconds S] [--qp N] [--denoise 1|2|3]";
    let (input, output) = match args {
        [a, b, ..] => (a, b),
        _ => return Err(USAGE.into()),
    };
    let (mut width, mut height, mut spp, mut fps, mut qp) = (640u32, 360u32, 32u32, 24u32, 24u32);
    let (mut time, mut seconds) = (0.0f32, None);
    let mut denoise = 2u8;
    let mut audio: Vec<i16> = Vec::new();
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
            "--denoise" => denoise = value.parse().ok().filter(|l| (1..=3).contains(l)).ok_or_else(bad)?,
            "--audio" => {
                let file = std::fs::read(value).map_err(|e| format!("{value}: {e}"))?;
                audio = wav::decode(&file)?;
            }
            "--time" => time = value.parse().map_err(|_| bad())?,
            "--seconds" => seconds = Some(value.parse::<f32>().map_err(|_| bad())?),
            _ => return Err(USAGE.into()),
        }
    }
    if width == 0 || height == 0 || width > 4096 || height > 4096 || spp == 0 {
        return Err("size must be 1 to 4096 and spp at least 1".into());
    }
    let path = Path::new(input);
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let model = match extension.as_str() {
        "glb" | "gltf" => Some(gltf::load(path)?),
        "obj" => Some(obj::load(path)?),
        _ => None,
    };
    let kind = Path::new(output).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if kind == "glb" || kind == "obj" {
        if model.is_some() {
            return Err("only a .scene file can be exported".into());
        }
        let text = std::fs::read_to_string(input).map_err(|e| format!("{input}: {e}"))?;
        let scene = Scene::parse_in(&text, Some(path.parent().unwrap_or(Path::new("."))))?;
        return save(&scene, Path::new(output), kind == "glb");
    }
    // Models move by their skeleton, scene files by keyframes.
    let scene = match &model {
        Some(_) => None,
        None => {
            let text = std::fs::read_to_string(input).map_err(|e| format!("{input}: {e}"))?;
            Some(Scene::parse_in(&text, Some(path.parent().unwrap_or(Path::new("."))))?)
        }
    };
    let frame = |t: f32| -> Result<Vec<u8>, String> {
        let (mut traced, camera) = match (&model, &scene) {
            (Some(m), _) => import::from_model_at(m, width as f32 / height as f32, t),
            (None, Some(scene)) => from_scene(scene, t)?,
            (None, None) => return Err("nothing to render".into()),
        };
        traced.denoise = denoise;
        Ok(traced.render(&camera, width, height, spp))
    };
    let data = if output.ends_with(".png") {
        png::encode(width, height, &frame(time)?)
    } else if output.ends_with(".mp4") {
        let mut encoder = Encoder::new(width, height, fps, qp)?;
        let last = scene.iter().flat_map(|s| &s.objects).flat_map(|o| &o.keys).map(|k| k.time).fold(0.0, f32::max);
        let last = model.as_ref().map_or(last, |m| m.animated_seconds());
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
        // Without --audio, the scene's own impacts are what is heard.
        match &scene {
            Some(s) if audio.is_empty() && (!s.impacts.is_empty() || !s.scrapes.is_empty()) => audio = soundtrack(s, length)?,
            _ => {}
        }
        encoder.set_audio(audio);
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

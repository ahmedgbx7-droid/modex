//! Writes hard test clips plus the pictures a decoder must produce, for checking
//! against a reference decoder. Usage: conformance folder
use engine_video::Encoder;

fn main() {
    let folder = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    std::fs::create_dir_all(&folder).expect("folder");
    let (w, h) = (178u32, 98u32);
    let mut seed = 7u32;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    for qp in [0u32, 12, 24, 30, 36, 44, 51] {
        let mut encoder = Encoder::new(w, h, 24, qp).expect("encoder");
        let mut expected = Vec::new();
        // The last 48 frames are mostly still, with a moving square: P frames,
        // frame_num wrapping and a second key frame.
        for index in 0..66u32 {
            let kind = if index < 6 { index } else if index < 54 { 6 } else { 7 };
            let mut rgb = Vec::new();
            for y in 0..h {
                for x in 0..w {
                    let p = match kind {
                        0 => [random() as u8, random() as u8, random() as u8],
                        1 => [(x * 3) as u8, (y * 5) as u8, (x + y) as u8],
                        2 => [if (x / 4 + y / 4) % 2 == 0 { 255 } else { 0 }; 3],
                        3 => [if x % 2 == 0 { 255 } else { 0 }, if y % 2 == 0 { 255 } else { 0 }, 255],
                        4 => [120 + (random() % 9) as u8, 60, (y / 16 * 40) as u8],
                        5 => [0, 0, 0],
                        // Panning texture: motion vectors in every direction, odd ones too.
                        7 => {
                            let step = index as i32 - 60;
                            let (u, v) = ((x as i32 + step * 5 + 512) as u32, (y as i32 - step * 3 + 512) as u32);
                            [((u / 6 * 37 + v / 5 * 91) % 251) as u8, (u * 3) as u8, (v * 5) as u8]
                        }
                        _ if x.abs_diff(index * 3) < 12 && y.abs_diff(40) < 12 => [250, 200, 40],
                        _ => [(x * 3) as u8, (y * 5) as u8, (x + y) as u8],
                    };
                    rgb.extend(p);
                }
            }
            let f = encoder.add_frame(&rgb).expect("frame");
            expected.extend(f.y);
            expected.extend(f.u);
            expected.extend(f.v);
        }
        std::fs::write(format!("{folder}/q{qp}.mp4"), encoder.finish().expect("mp4")).expect("write");
        std::fs::write(format!("{folder}/q{qp}.yuv"), expected).expect("write");
    }
}

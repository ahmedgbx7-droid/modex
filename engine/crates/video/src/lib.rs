//! H.264 (constrained baseline, intra key frames and motion compensated P frames) in MP4, with no external libraries.
mod bits;
mod cavlc;
mod h264;
mod mp4;

pub use h264::Frame;

/// Collects RGB frames and returns a playable MP4.
pub struct Encoder {
    coder: h264::Coder,
    fps: u32,
    samples: Vec<Vec<u8>>,
    audio: Vec<i16>,
    /// Sample numbers (from 1) of the key frames.
    keys: Vec<u32>,
}

impl Encoder {
    /// `qp` is 0 (best) to 51 (smallest); 23 to 28 suits renders.
    pub fn new(width: u32, height: u32, fps: u32, qp: u32) -> Result<Self, String> {
        if width < 2 || height < 2 || width % 2 != 0 || height % 2 != 0 || width > 1920 || height > 1920 {
            return Err("width and height must be even and between 2 and 1920".into());
        }
        if fps == 0 || fps > 120 {
            return Err("fps must be 1 to 120".into());
        }
        Ok(Self { coder: h264::Coder::new(width as usize, height as usize, qp.min(51)), fps, samples: Vec::new(), audio: Vec::new(), keys: Vec::new() })
    }

    /// Add one `width * height * 3` RGB frame. Returns what a decoder will show.
    pub fn add_frame(&mut self, rgb: &[u8]) -> Result<Frame, String> {
        let expected = self.coder.width * self.coder.height * 3;
        if rgb.len() != expected {
            return Err(format!("RGB frame is {}, expected {expected}", rgb.len()));
        }
        // A key frame every two seconds keeps the file seekable.
        let gop = self.fps as usize * 2;
        let (index, key) = (self.samples.len(), self.samples.len() % gop == 0);
        let (slice, decoded) = self.coder.encode(rgb, (index / gop % 2) as u32, key);
        if key {
            self.keys.push(index as u32 + 1);
        }
        let mut sample = (slice.len() as u32).to_be_bytes().to_vec();
        sample.extend(slice);
        self.samples.push(sample);
        Ok(decoded)
    }

    /// Aim for about `kbps` in P frames by lowering quality when needed. Quality never
    /// goes above the `qp` given to `new`; key frames use the current quality.
    pub fn set_bitrate(&mut self, kbps: u32) {
        self.coder.budget = Some((kbps as usize * 125 / self.fps as usize).max(1));
    }

    /// Interleaved 48 kHz stereo samples, played from the first frame.
    pub fn set_audio(&mut self, samples: Vec<i16>) {
        self.audio = samples;
    }

    pub fn finish(self) -> Result<Vec<u8>, String> {
        if self.samples.is_empty() {
            return Err("no frames".into());
        }
        let c = &self.coder;
        Ok(mp4::write(c.width as u32, c.height as u32, self.fps, &c.sps(self.fps), &c.pps(), &self.samples, &self.keys, &self.audio))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(len: usize) -> Vec<u8> {
        let mut x = 0x1234_5678u32;
        (0..len)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x as u8
            })
            .collect()
    }

    #[test]
    fn flat_and_gradient_frames_stay_close() {
        let (w, h) = (50usize, 34usize);
        let rgb: Vec<u8> = (0..w * h).flat_map(|i| [(i % w * 4) as u8, (i / w * 6) as u8, 90]).collect();
        let mut e = Encoder::new(50, 34, 24, 20).unwrap();
        let out = e.add_frame(&rgb).unwrap();
        assert_eq!((out.y.len(), out.u.len(), out.v.len()), (w * h, w * h / 4, w * h / 4));
        let source = h264::to_yuv(&rgb, w, h);
        let error: f64 = out.y.iter().zip(&source.y).map(|(&a, &b)| (a as f64 - b as f64).powi(2)).sum();
        let psnr = 10.0 * (255.0f64 * 255.0 / (error / (w * h) as f64).max(1e-9)).log10();
        assert!(psnr > 38.0, "psnr {psnr}");
    }

    #[test]
    fn noise_encodes_at_every_quality() {
        for qp in [0, 26, 51] {
            let mut e = Encoder::new(48, 32, 30, qp).unwrap();
            e.add_frame(&noise(48 * 32 * 3)).unwrap();
            let file = e.finish().unwrap();
            assert_eq!(&file[4..8], b"ftyp");
        }
    }

    #[test]
    fn audio_adds_a_sound_track() {
        let mut e = Encoder::new(32, 32, 24, 30).unwrap();
        e.add_frame(&[0; 32 * 32 * 3]).unwrap();
        e.set_audio(vec![0x1234; 9600]);
        let file = e.finish().unwrap();
        for tag in [b"soun", b"sowt"] {
            assert!(file.windows(4).any(|w| w == tag));
        }
    }

    #[test]
    fn unchanged_frames_cost_almost_nothing() {
        let mut e = Encoder::new(64, 48, 24, 26).unwrap();
        let rgb = noise(64 * 48 * 3);
        let first = e.add_frame(&rgb).unwrap();
        let mut again = first.clone();
        for _ in 0..20 {
            again = e.add_frame(&[0; 64 * 48 * 3]).unwrap();
        }
        assert_ne!(first, again);
        assert!(e.samples[2].len() < 16, "{}", e.samples[2].len());
    }

    /// Blocky noise that moves `shift` pixels to the right.
    fn panned(shift: usize) -> Vec<u8> {
        let tiles = noise(64 * 64);
        (0..96 * 64).flat_map(|i| [tiles[(i / 96 / 4) * 64 + (i % 96 + 200 - shift) / 4]; 3]).collect()
    }

    #[test]
    fn motion_is_found() {
        let mut e = Encoder::new(96, 64, 24, 26).unwrap();
        e.add_frame(&panned(0)).unwrap();
        e.add_frame(&panned(3)).unwrap();
        let (key, moved) = (e.samples[0].len(), e.samples[1].len());
        assert!(moved * 3 < key, "{moved} against {key}");
    }

    #[test]
    fn a_bit_rate_shrinks_the_file() {
        let size = |kbps: Option<u32>| {
            let mut e = Encoder::new(64, 48, 24, 20).unwrap();
            if let Some(k) = kbps {
                e.set_bitrate(k);
            }
            // Two unrelated pictures in turn, so every P picture is over budget.
            let both = noise(64 * 48 * 3 * 2);
            for i in 0..40 {
                e.add_frame(&both[i % 2 * 64 * 48 * 3..][..64 * 48 * 3]).unwrap();
            }
            e.finish().unwrap().len()
        };
        assert!(size(Some(50)) < size(None) * 3 / 4);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(Encoder::new(33, 32, 24, 26).is_err());
        assert!(Encoder::new(32, 32, 0, 26).is_err());
        assert!(Encoder::new(32, 32, 24, 26).unwrap().add_frame(&[0; 5]).is_err());
        assert!(Encoder::new(32, 32, 24, 26).unwrap().finish().is_err());
    }
}

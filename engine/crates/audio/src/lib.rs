//! Collision sound from real recordings (see samples/CREDITS.md); modal synthesis
//! covers materials without one. No external crates, deterministic.

pub mod wav;

pub const SAMPLE_RATE: u32 = 48_000;
const SR: f32 = SAMPLE_RATE as f32;
const TAU: f32 = std::f32::consts::TAU;
/// Impacts slower than this (m/s) are resting contact and stay silent.
pub const MIN_SPEED: f32 = 0.08;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Material {
    Wood,
    Metal,
    Glass,
    Rubber,
    Stone,
}

struct Voice {
    /// Fundamental in Hz of a 0.3 m object.
    base: f32,
    /// (frequency ratio, gain, T60 decay in seconds)
    modes: &'static [(f32, f32, f32)],
    /// Contact time in seconds: softer surfaces excite fewer high modes.
    contact: f32,
    noise: f32,
}

impl Material {
    fn voice(self) -> Voice {
        let (base, contact, noise, modes): (f32, f32, f32, &'static [(f32, f32, f32)]) = match self {
            Material::Wood => (210.0, 0.00035, 0.35, &[(1.0, 1.0, 0.16), (2.57, 0.55, 0.09), (4.9, 0.3, 0.05), (8.1, 0.15, 0.03)]),
            Material::Metal => (320.0, 0.00008, 0.15, &[(1.0, 0.7, 1.6), (2.76, 0.6, 1.3), (5.4, 0.45, 0.9), (8.93, 0.3, 0.6), (13.34, 0.2, 0.35)]),
            Material::Glass => (900.0, 0.00006, 0.2, &[(1.0, 0.8, 0.7), (2.32, 0.6, 0.5), (4.25, 0.4, 0.3), (6.63, 0.25, 0.18)]),
            Material::Rubber => (90.0, 0.004, 0.1, &[(1.0, 1.0, 0.09), (1.8, 0.35, 0.05)]),
            Material::Stone => (480.0, 0.00012, 0.8, &[(1.0, 0.8, 0.07), (1.93, 0.6, 0.05), (3.41, 0.45, 0.035), (5.2, 0.3, 0.025)]),
        };
        Voice { base, modes, contact, noise }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub material: Material,
    /// Largest dimension in metres.
    pub size: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Impact {
    pub time_s: f32,
    pub position: [f32; 3],
    /// Closing speed along the contact normal, m/s.
    pub normal_speed: f32,
    pub a: Body,
    pub b: Body,
}

/// Camera: where it is and its unit right vector.
#[derive(Clone, Copy, Debug)]
pub struct Listener {
    pub position: [f32; 3],
    pub right: [f32; 3],
}

fn noise(state: &mut u32) -> f32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    (*state as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// Constant-power (left, right) gains including distance falloff.
fn spatial(l: &Listener, p: [f32; 3]) -> (f32, f32) {
    let d = [p[0] - l.position[0], p[1] - l.position[1], p[2] - l.position[2]];
    let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-3);
    let pan = ((d[0] * l.right[0] + d[1] * l.right[1] + d[2] * l.right[2]) / dist).clamp(-1.0, 1.0);
    let angle = (pan * 0.8 + 1.0) * std::f32::consts::FRAC_PI_4;
    let gain = 1.0 / (1.0 + dist / 6.0);
    (angle.cos() * gain, angle.sin() * gain)
}

macro_rules! wav_files {
    ($($name:literal),+) => { &[$(include_bytes!(concat!("../samples/", $name, ".wav")) as &[u8]),+] };
}

fn recordings(material: Material) -> &'static [&'static [u8]] {
    match material {
        Material::Wood => wav_files!("wood_hit_01", "wood_hit_02", "wood_hit_03"),
        Material::Metal => wav_files!("metal_hit_01", "metal_hit_02", "metal_hit_03"),
        Material::Glass => wav_files!("glass_hit_01", "glass_hit_02"),
        Material::Stone => wav_files!("rock_hit_01"),
        Material::Rubber => &[],
    }
}

/// The samples of a canonical mono 16-bit WAV.
fn mono(file: &[u8]) -> Vec<f32> {
    let data = file.windows(4).position(|w| w == b"data").map_or(file.len(), |i| i + 8);
    file.get(data..)
        .unwrap_or(&[])
        .chunks_exact(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
        .collect()
}

/// Play a recording: bigger objects slower and lower, gentle hits quieter and duller.
fn play(out: &mut [[f32; 2]], start: usize, sample: &[f32], size: f32, speed: f32, gains: (f32, f32)) {
    let rate = (0.3 / size.clamp(0.03, 5.0)).powf(0.4).clamp(0.6, 1.7);
    let level = 0.8 * (speed / 5.0).min(1.2);
    let open = (speed / 3.0).clamp(0.25, 1.0);
    let mut low = 0.0;
    for (n, frame) in out.iter_mut().skip(start).enumerate() {
        let at = n as f32 * rate;
        let i = at as usize;
        if i + 1 >= sample.len() {
            break;
        }
        let s = sample[i] + (sample[i + 1] - sample[i]) * (at - i as f32);
        low += (s - low) * open;
        frame[0] += low * level * gains.0;
        frame[1] += low * level * gains.1;
    }
}

fn strike(out: &mut [[f32; 2]], start: usize, body: Body, other: Body, speed: f32, gains: (f32, f32), seed: u32) {
    let bank = recordings(body.material);
    if !bank.is_empty() {
        let sample = mono(bank[(seed >> 16) as usize % bank.len()]);
        play(out, start, &sample, body.size, speed, gains);
        return;
    }
    let v = body.material.voice();
    // The softer side sets the contact time; harder hits shorten it (brighter).
    let contact = v.contact.max(other.material.voice().contact) / (1.0 + 0.25 * speed);
    let pitch = (0.3 / body.size.clamp(0.03, 5.0)).powf(0.8);
    let level = 0.35 * (speed / 5.0).min(1.5);
    let mut rng = seed | 1;
    for (i, &(ratio, gain, t60)) in v.modes.iter().enumerate() {
        let jitter = 1.0 + 0.015 * noise(&mut rng);
        let freq = v.base * pitch * ratio * jitter;
        if freq >= SR * 0.45 {
            continue;
        }
        let amp = level * gain / (1.0 + (freq * contact * 3.0).powi(2));
        let decay = (-6.9 / (t60 * SR)).exp();
        let step = TAU * freq / SR;
        let mut env = amp;
        for (n, frame) in out.iter_mut().skip(start).take((t60 * SR) as usize).enumerate() {
            let s = env * (step * n as f32).sin();
            frame[0] += s * gains.0;
            frame[1] += s * gains.1;
            env *= decay;
        }
    }
    // Short filtered noise burst: the "click" of the surfaces touching.
    let len = ((contact * 8.0).clamp(0.002, 0.02) * SR) as usize;
    let smooth = (-TAU / (contact.max(1e-5) * SR * 4.0)).exp();
    let mut low = 0.0;
    for (n, frame) in out.iter_mut().skip(start).take(len).enumerate() {
        low = low * smooth + noise(&mut rng) * (1.0 - smooth);
        let fade = 1.0 - n as f32 / len as f32;
        let s = low * v.noise * level * fade * fade;
        frame[0] += s * gains.0;
        frame[1] += s * gains.1;
    }
}

/// A stretch of sliding or rolling contact.
#[derive(Clone, Copy, Debug)]
pub struct Scrape {
    pub start_s: f32,
    pub duration_s: f32,
    pub position: [f32; 3],
    /// Speed across the surface, m/s.
    pub speed: f32,
    /// True for rolling: smoother and quieter than sliding.
    pub rolling: bool,
    pub a: Body,
    pub b: Body,
}

/// Surface roughness noise driving the resonances of both bodies; added to `out`.
pub fn add_scrapes(out: &mut [[f32; 2]], scrapes: &[Scrape], listener: &Listener) {
    for (i, sc) in scrapes.iter().enumerate() {
        if sc.speed < MIN_SPEED || sc.start_s < 0.0 || sc.duration_s <= 0.0 {
            continue;
        }
        let start = (sc.start_s * SR) as usize;
        let len = (sc.duration_s * SR) as usize;
        let fade = (len / 4).clamp(1, 480);
        let gains = spatial(listener, sc.position);
        let level = if sc.rolling { 0.04 } else { 0.1 } * (sc.speed / 3.0).min(1.5);
        // Faster movement crosses more bumps per second: brighter noise.
        let cutoff = (sc.speed * if sc.rolling { 250.0 } else { 1200.0 }).clamp(80.0, 8000.0);
        let smooth = (-TAU * cutoff / SR).exp();
        for (k, body) in [sc.a, sc.b].into_iter().enumerate() {
            let v = body.material.voice();
            let pitch = (0.3 / body.size.clamp(0.03, 5.0)).powf(0.8);
            // (b1, b2, input gain, y1, y2) of a two-pole resonator per mode.
            let mut modes: Vec<[f32; 5]> = v
                .modes
                .iter()
                .filter(|m| v.base * pitch * m.0 < SR * 0.45)
                .map(|&(ratio, gain, t60)| {
                    // Contact damps the ringing, so it dies far sooner than after a hit.
                    let r = (-6.9 / (t60.min(0.05) * SR)).exp();
                    let w = TAU * v.base * pitch * ratio / SR;
                    [2.0 * r * w.cos(), -r * r, gain * (1.0 - r) * w.sin() * 4.0, 0.0, 0.0]
                })
                .collect();
            let mut rng = (i as u32).wrapping_mul(0x9E37_79B9).wrapping_add(k as u32) | 1;
            let mut low = 0.0f32;
            for (n, frame) in out.iter_mut().skip(start).take(len).enumerate() {
                low = low * smooth + noise(&mut rng) * (1.0 - smooth);
                let mut s = low * v.noise;
                for m in &mut modes {
                    let y = m[0] * m[3] + m[1] * m[4] + m[2] * low;
                    m[4] = m[3];
                    m[3] = y;
                    s += y;
                }
                let envelope = (n.min(len - 1 - n) as f32 / fade as f32).min(1.0);
                let s = s * level * envelope;
                frame[0] = (frame[0] + s * gains.0).clamp(-1.0, 1.0);
                frame[1] = (frame[1] + s * gains.1).clamp(-1.0, 1.0);
            }
        }
    }
}

/// Small room: four damped combs per channel.
fn reverb(buf: &mut [[f32; 2]], wet: f32) {
    let dry: Vec<f32> = buf.iter().map(|f| (f[0] + f[1]) * 0.5).collect();
    for ch in 0..2 {
        for &delay in &[1557usize, 1617, 1491, 1422] {
            let delay = delay + ch * 23;
            let mut line = vec![0.0f32; delay];
            let mut low = 0.0;
            for (n, &x) in dry.iter().enumerate() {
                let y = line[n % delay];
                low = y * 0.7 + low * 0.3;
                line[n % delay] = x + low * 0.72;
                buf[n][ch] += y * wet * 0.25;
            }
        }
    }
}

/// Hits closer together than this are heard as one: the strongest.
const GAP_S: f32 = 0.12;

fn audible(impacts: &[Impact]) -> Vec<&Impact> {
    let mut by_strength: Vec<&Impact> =
        impacts.iter().filter(|h| h.normal_speed >= MIN_SPEED && h.time_s >= 0.0).collect();
    by_strength.sort_by(|a, b| b.normal_speed.total_cmp(&a.normal_speed));
    let mut kept: Vec<&Impact> = Vec::new();
    for hit in by_strength {
        if kept.iter().all(|k| (k.time_s - hit.time_s).abs() >= GAP_S) {
            kept.push(hit);
        }
    }
    kept
}

/// One collision makes one sound. Stone is the ground, so the other body speaks;
/// otherwise the larger body, which carries more of the noise.
fn voice_of(hit: &Impact) -> (Body, Body) {
    let (a, b) = (hit.a, hit.b);
    let first = match (a.material == Material::Stone, b.material == Material::Stone) {
        (false, true) => true,
        (true, false) => false,
        _ => a.size >= b.size,
    };
    if first {
        (a, b)
    } else {
        (b, a)
    }
}

/// Mix all impacts into stereo frames covering `duration_s`.
pub fn render(impacts: &[Impact], listener: &Listener, duration_s: f32) -> Vec<[f32; 2]> {
    let mut out = vec![[0.0f32; 2]; (duration_s.max(0.0) * SR) as usize];
    for hit in audible(impacts) {
        let start = (hit.time_s * SR) as usize;
        let gains = spatial(listener, hit.position);
        let (body, other) = voice_of(hit);
        // The same object always sounds the same.
        strike(&mut out, start, body, other, hit.normal_speed, gains, body.size.to_bits());
    }
    reverb(&mut out, 0.03);
    for frame in &mut out {
        frame[0] = frame[0].tanh();
        frame[1] = frame[1].tanh();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const EARS: Listener = Listener { position: [0.0, 0.0, 3.0], right: [1.0, 0.0, 0.0] };

    fn hit(material: Material, size: f32, speed: f32, x: f32) -> Vec<[f32; 2]> {
        let body = Body { material, size };
        let impact = Impact { time_s: 0.0, position: [x, 0.0, 0.0], normal_speed: speed, a: body, b: body };
        render(&[impact], &EARS, 1.0)
    }

    fn energy(s: &[[f32; 2]], ch: usize) -> f32 {
        s.iter().map(|f| f[ch] * f[ch]).sum()
    }

    fn crossings(s: &[[f32; 2]]) -> usize {
        s[..4800].windows(2).filter(|w| (w[0][0] < 0.0) != (w[1][0] < 0.0)).count()
    }

    #[test]
    fn every_recording_loads() {
        for m in [Material::Wood, Material::Metal, Material::Glass, Material::Stone] {
            for file in recordings(m) {
                assert!(mono(file).len() > 2_000);
            }
        }
    }

    #[test]
    fn a_cluster_of_hits_is_one_sound() {
        let body = Body { material: Material::Wood, size: 0.3 };
        let at = |time_s, normal_speed| Impact { time_s, position: [0.0; 3], normal_speed, a: body, b: body };
        let one = render(&[at(0.0, 3.0)], &EARS, 1.0);
        let many = render(&[at(0.0, 3.0), at(0.02, 2.0), at(0.05, 1.0)], &EARS, 1.0);
        assert_eq!(one, many);
    }

    #[test]
    fn deterministic() {
        assert_eq!(hit(Material::Wood, 0.3, 2.0, 0.0), hit(Material::Wood, 0.3, 2.0, 0.0));
    }

    #[test]
    fn resting_contact_is_silent() {
        assert_eq!(energy(&hit(Material::Stone, 0.3, 0.01, 0.0), 0), 0.0);
    }

    #[test]
    fn harder_hit_is_louder() {
        assert!(energy(&hit(Material::Wood, 0.3, 4.0, 0.0), 0) > energy(&hit(Material::Wood, 0.3, 1.0, 0.0), 0));
    }

    #[test]
    fn bigger_is_lower() {
        assert!(crossings(&hit(Material::Metal, 1.0, 2.0, 0.0)) < crossings(&hit(Material::Metal, 0.1, 2.0, 0.0)));
    }

    #[test]
    fn pans_to_the_side() {
        let s = hit(Material::Glass, 0.2, 2.0, 3.0);
        assert!(energy(&s, 1) > energy(&s, 0));
    }

    fn scrape(speed: f32, rolling: bool) -> Vec<[f32; 2]> {
        let body = Body { material: Material::Wood, size: 0.3 };
        let sc = Scrape { start_s: 0.0, duration_s: 0.5, position: [0.0; 3], speed, rolling, a: body, b: body };
        let mut out = vec![[0.0; 2]; 48_000];
        add_scrapes(&mut out, &[sc], &EARS);
        out
    }

    #[test]
    fn scraping_is_heard_only_while_moving() {
        let s = scrape(2.0, false);
        assert!(energy(&s[..24_000], 0) > 0.0);
        assert_eq!(energy(&s[24_000..], 0), 0.0);
        assert_eq!(energy(&scrape(0.0, false), 0), 0.0);
    }

    #[test]
    fn rolling_is_quieter_than_sliding() {
        assert!(energy(&scrape(2.0, true), 0) < energy(&scrape(2.0, false), 0));
    }

    #[test]
    fn metal_rings_longer_than_rubber() {
        let tail = |m| energy(&hit(m, 0.3, 3.0, 0.0)[7_200..], 0);
        assert!(tail(Material::Metal) > tail(Material::Rubber));
    }
}

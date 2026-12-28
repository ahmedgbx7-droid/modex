//! Intra 16x16 key frames; P frames skip macroblocks that have not changed and code the rest intra.
//! Every skip has a zero motion vector, so the predicted skip vector is always zero.
//! The deblocking filter is off, so reconstruction is prediction plus residual.
use crate::bits::Bits;
use crate::cavlc;

/// Planar 4:2:0 picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
}

/// BT.709 limited range; chroma is the average of each 2x2 block.
pub fn to_yuv(rgb: &[u8], width: usize, height: usize) -> Frame {
    let at = |x: usize, y: usize| {
        let i = (y * width + x) * 3;
        [rgb[i] as f32, rgb[i + 1] as f32, rgb[i + 2] as f32]
    };
    let byte = |v: f32| v.round().clamp(0.0, 255.0) as u8;
    let mut f = Frame { y: Vec::new(), u: Vec::new(), v: Vec::new() };
    for y in 0..height {
        for x in 0..width {
            let [r, g, b] = at(x, y);
            f.y.push(byte(16.0 + 0.1826 * r + 0.6142 * g + 0.0620 * b));
        }
    }
    for y in (0..height).step_by(2) {
        for x in (0..width).step_by(2) {
            let mut sum = [0.0f32; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = at(x + dx, y + dy);
                for k in 0..3 {
                    sum[k] += p[k] * 0.25;
                }
            }
            let [r, g, b] = sum;
            f.u.push(byte(128.0 - 0.1006 * r - 0.3386 * g + 0.4392 * b));
            f.v.push(byte(128.0 + 0.4392 * r - 0.3989 * g - 0.0403 * b));
        }
    }
    f
}

const ZIGZAG: [usize; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];
const MF: [[i32; 3]; 6] = [
    [13107, 5243, 8066], [11916, 4660, 7490], [10082, 4194, 6554],
    [9362, 3647, 5825], [8192, 3355, 5243], [7282, 2893, 4559],
];
const V: [[i32; 3]; 6] = [[10, 16, 13], [11, 18, 14], [13, 20, 16], [14, 23, 18], [16, 25, 20], [18, 29, 23]];
const CHROMA_QP: [u32; 22] = [29, 30, 31, 32, 32, 33, 34, 34, 35, 35, 36, 36, 37, 37, 37, 38, 38, 38, 39, 39, 39, 39];
/// Keeps every level inside what baseline CAVLC can express.
const MAX_LEVEL: i32 = 2000;

/// Which of the three scale factors raster position `i` uses.
fn class(i: usize) -> usize {
    match ((i / 4) % 2, i % 2) {
        (0, 0) => 0,
        (1, 1) => 1,
        _ => 2,
    }
}

fn quantise(w: i32, mf: i32, offset: i32, shift: u32) -> i32 {
    let level = ((w.abs() as i64 * mf as i64 + offset as i64) >> shift) as i32;
    level.min(MAX_LEVEL) * w.signum()
}

fn forward(x: [i32; 16]) -> [i32; 16] {
    let pass = |a: i32, b: i32, c: i32, d: i32| {
        [a + b + c + d, 2 * a + b - c - 2 * d, a - b - c + d, a - 2 * b + 2 * c - d]
    };
    let mut t = [0; 16];
    for r in 0..4 {
        t[r * 4..r * 4 + 4].copy_from_slice(&pass(x[r * 4], x[r * 4 + 1], x[r * 4 + 2], x[r * 4 + 3]));
    }
    let mut out = [0; 16];
    for c in 0..4 {
        for (r, v) in pass(t[c], t[c + 4], t[c + 8], t[c + 12]).into_iter().enumerate() {
            out[r * 4 + c] = v;
        }
    }
    out
}

/// The decoder's inverse transform (spec 8.6.4.2), rows first.
fn inverse(d: [i32; 16]) -> [i32; 16] {
    let pass = |a: i32, b: i32, c: i32, d: i32| {
        let (e0, e1, e2, e3) = (a + c, a - c, (b >> 1) - d, b + (d >> 1));
        [e0 + e3, e1 + e2, e1 - e2, e0 - e3]
    };
    let mut t = [0; 16];
    for r in 0..4 {
        t[r * 4..r * 4 + 4].copy_from_slice(&pass(d[r * 4], d[r * 4 + 1], d[r * 4 + 2], d[r * 4 + 3]));
    }
    let mut out = [0; 16];
    for c in 0..4 {
        for (r, v) in pass(t[c], t[c + 4], t[c + 8], t[c + 12]).into_iter().enumerate() {
            out[r * 4 + c] = (v + 32) >> 6;
        }
    }
    out
}

fn hadamard(x: [i32; 16]) -> [i32; 16] {
    let pass = |a: i32, b: i32, c: i32, d: i32| [a + b + c + d, a + b - c - d, a - b - c + d, a - b + c - d];
    let mut t = [0; 16];
    for r in 0..4 {
        t[r * 4..r * 4 + 4].copy_from_slice(&pass(x[r * 4], x[r * 4 + 1], x[r * 4 + 2], x[r * 4 + 3]));
    }
    let mut out = [0; 16];
    for c in 0..4 {
        for (r, v) in pass(t[c], t[c + 4], t[c + 8], t[c + 12]).into_iter().enumerate() {
            out[r * 4 + c] = v;
        }
    }
    out
}

fn hadamard2(c: [i32; 4]) -> [i32; 4] {
    [c[0] + c[1] + c[2] + c[3], c[0] - c[1] + c[2] - c[3], c[0] + c[1] - c[2] - c[3], c[0] - c[1] - c[2] + c[3]]
}

/// One plane being encoded: source, reconstruction and per-4x4 coefficient counts.
struct Plane {
    source: Vec<u8>,
    decoded: Vec<u8>,
    width: usize,
    counts: Vec<u8>,
}

impl Plane {
    /// Pad `data` by repeating its edges up to the macroblock size.
    fn new(data: &[u8], w: usize, h: usize, full_w: usize, full_h: usize) -> Self {
        let mut source = Vec::with_capacity(full_w * full_h);
        for y in 0..full_h {
            for x in 0..full_w {
                source.push(data[y.min(h - 1) * w + x.min(w - 1)]);
            }
        }
        Self { source, decoded: vec![0; full_w * full_h], width: full_w, counts: vec![0; full_w * full_h / 16] }
    }

    /// Predicted number of coefficients for the block at (bx, by), in blocks.
    fn nc(&self, bx: usize, by: usize) -> i32 {
        let stride = self.width / 4;
        let left = (bx > 0).then(|| self.counts[by * stride + bx - 1] as i32);
        let top = (by > 0).then(|| self.counts[(by - 1) * stride + bx] as i32);
        match (left, top) {
            (Some(a), Some(b)) => (a + b + 1) >> 1,
            (Some(a), None) => a,
            (None, Some(b)) => b,
            _ => 0,
        }
    }

    fn top(&self, x: usize, y: usize, n: usize) -> Option<Vec<i32>> {
        (y > 0).then(|| (0..n).map(|i| self.decoded[(y - 1) * self.width + x + i] as i32).collect())
    }

    fn left(&self, x: usize, y: usize, n: usize) -> Option<Vec<i32>> {
        (x > 0).then(|| (0..n).map(|i| self.decoded[(y + i) * self.width + x - 1] as i32).collect())
    }

    fn cost(&self, x: usize, y: usize, n: usize, p: &[i32]) -> i32 {
        (0..n * n).map(|i| (self.source[(y + i / n) * self.width + x + i % n] as i32 - p[i]).abs()).sum()
    }

    fn residual(&self, x: usize, y: usize, n: usize, p: &[i32], bx: usize, by: usize) -> [i32; 16] {
        std::array::from_fn(|i| {
            let (dx, dy) = (bx * 4 + i % 4, by * 4 + i / 4);
            self.source[(y + dy) * self.width + x + dx] as i32 - p[dy * n + dx]
        })
    }

    fn store(&mut self, x: usize, y: usize, n: usize, p: &[i32], bx: usize, by: usize, r: [i32; 16]) {
        for i in 0..16 {
            let (dx, dy) = (bx * 4 + i % 4, by * 4 + i / 4);
            self.decoded[(y + dy) * self.width + x + dx] = (p[dy * n + dx] + r[i]).clamp(0, 255) as u8;
        }
    }

    /// True when every 4x4 block of the macroblock is within `limit` (summed error) of `reference`.
    fn unchanged(&self, reference: &[u8], x: usize, y: usize, n: usize, limit: i32) -> bool {
        (0..n / 4).all(|by| {
            (0..n / 4).all(|bx| {
                let error: i32 = (0..16)
                    .map(|i| {
                        let at = (y + by * 4 + i / 4) * self.width + x + bx * 4 + i % 4;
                        (self.source[at] as i32 - reference[at] as i32).abs()
                    })
                    .sum();
                error <= limit
            })
        })
    }

    fn copy(&mut self, reference: &[u8], x: usize, y: usize, n: usize) {
        for row in y..y + n {
            let at = row * self.width + x;
            self.decoded[at..at + n].copy_from_slice(&reference[at..at + n]);
        }
    }

    fn crop(&self, w: usize, h: usize) -> Vec<u8> {
        (0..h).flat_map(|y| self.decoded[y * self.width..y * self.width + w].iter().copied()).collect()
    }
}

/// Luma prediction; returns the mode with the smallest error.
fn predict_luma(p: &Plane, x: usize, y: usize) -> (u32, Vec<i32>) {
    let (top, left) = (p.top(x, y, 16), p.left(x, y, 16));
    let sum = |v: &Vec<i32>| v.iter().sum::<i32>();
    let dc = match (&top, &left) {
        (Some(t), Some(l)) => (sum(t) + sum(l) + 16) >> 5,
        (Some(s), None) | (None, Some(s)) => (sum(s) + 8) >> 4,
        _ => 128,
    };
    let mut best = (2, vec![dc; 256]);
    let mut cost = p.cost(x, y, 16, &best.1);
    let vertical = top.map(|t| (0u32, (0..256).map(|i| t[i % 16]).collect::<Vec<_>>()));
    let horizontal = left.map(|l| (1u32, (0..256).map(|i| l[i / 16]).collect::<Vec<_>>()));
    for candidate in [vertical, horizontal].into_iter().flatten() {
        let c = p.cost(x, y, 16, &candidate.1);
        if c < cost {
            cost = c;
            best = candidate;
        }
    }
    best
}

/// Chroma prediction for one plane in mode 0 (DC), 1 (horizontal) or 2 (vertical).
fn predict_chroma(p: &Plane, x: usize, y: usize, mode: u32) -> Option<Vec<i32>> {
    let (top, left) = (p.top(x, y, 8), p.left(x, y, 8));
    match mode {
        1 => left.map(|l| (0..64).map(|i| l[i / 8]).collect()),
        2 => top.map(|t| (0..64).map(|i| t[i % 8]).collect()),
        _ => {
            let mut out = vec![0; 64];
            for (bx, by) in [(0, 0), (4, 0), (0, 4), (4, 4)] {
                let t = top.as_ref().map(|t| t[bx..bx + 4].iter().sum::<i32>());
                let l = left.as_ref().map(|l| l[by..by + 4].iter().sum::<i32>());
                let one = |s: i32| (s + 2) >> 2;
                let dc = match (bx, by) {
                    (4, 0) => t.or(l).map_or(128, one),
                    (0, 4) => l.or(t).map_or(128, one),
                    _ => match (t, l) {
                        (Some(t), Some(l)) => (t + l + 4) >> 3,
                        _ => t.or(l).map_or(128, one),
                    },
                };
                for i in 0..16 {
                    out[(by + i / 4) * 8 + bx + i % 4] = dc;
                }
            }
            Some(out)
        }
    }
}

/// AC levels in scan order (positions 1 to 15) and their reconstruction scale.
fn ac_levels(w: &[i32; 16], qp: u32) -> [i32; 15] {
    let (m, shift) = ((qp % 6) as usize, 15 + qp / 6);
    std::array::from_fn(|k| {
        let i = ZIGZAG[k + 1];
        quantise(w[i], MF[m][class(i)], (1 << shift) / 3, shift)
    })
}

fn rebuild(dc: i32, ac: &[i32; 15], qp: u32) -> [i32; 16] {
    let m = (qp % 6) as usize;
    let mut d = [0; 16];
    d[0] = dc;
    for (k, &level) in ac.iter().enumerate() {
        let i = ZIGZAG[k + 1];
        d[i] = (level * V[m][class(i)]) << (qp / 6);
    }
    inverse(d)
}

fn count(levels: &[i32]) -> u8 {
    levels.iter().filter(|&&l| l != 0).count() as u8
}

pub struct Coder {
    pub width: usize,
    pub height: usize,
    qp: u32,
    /// The last decoded picture at full macroblock size.
    reference: Option<[Vec<u8>; 3]>,
    frame_num: u32,
}

impl Coder {
    pub fn new(width: usize, height: usize, qp: u32) -> Self {
        Self { width, height, qp, reference: None, frame_num: 0 }
    }

    fn macroblocks(&self) -> (usize, usize) {
        ((self.width + 15) / 16, (self.height + 15) / 16)
    }

    pub fn sps(&self, fps: u32) -> Vec<u8> {
        let (mw, mh) = self.macroblocks();
        let size = mw * mh;
        let rate = size * fps as usize;
        let level = [(30, 1620, 40_500), (31, 3600, 108_000), (32, 5120, 216_000), (40, 8192, 245_760), (42, 8704, 522_240)]
            .iter()
            .find(|l| size <= l.1 && rate <= l.2)
            .map_or(51, |l| l.0);
        let mut b = Bits::default();
        b.put(8, 66); // baseline
        b.put(8, 0xc0); // constrained
        b.put(8, level);
        b.ue(0); // sps id
        b.ue(0); // log2_max_frame_num - 4
        b.ue(2); // picture order follows decoding order
        b.ue(1); // reference frames
        b.put(1, 0);
        b.ue(mw as u32 - 1);
        b.ue(mh as u32 - 1);
        b.put(1, 1); // frames only
        b.put(1, 1); // direct 8x8 inference
        let (right, bottom) = ((mw * 16 - self.width) / 2, (mh * 16 - self.height) / 2);
        b.put(1, (right > 0 || bottom > 0) as u32);
        if right > 0 || bottom > 0 {
            b.ue(0);
            b.ue(right as u32);
            b.ue(0);
            b.ue(bottom as u32);
        }
        b.put(1, 1); // VUI, to name the colour space
        b.put(2, 0); // no aspect ratio, no overscan
        b.put(1, 1); // video signal type
        b.put(3, 5);
        b.put(1, 0); // limited range
        b.put(1, 1); // colour description: BT.709
        b.put(8, 1);
        b.put(8, 1);
        b.put(8, 1);
        b.put(6, 0); // no chroma location, timing, HRD, pic struct or restrictions
        b.into_nal(0x67)
    }

    pub fn pps(&self) -> Vec<u8> {
        let mut b = Bits::default();
        b.ue(0); // pps id
        b.ue(0); // sps id
        b.put(2, 0); // CAVLC, no field order
        b.ue(0); // one slice group
        b.ue(0);
        b.ue(0);
        b.put(3, 0); // no weighted prediction
        b.se(0); // qp 26
        b.se(0);
        b.se(0); // chroma qp offset
        b.put(1, 1); // deblocking control in slice headers
        b.put(2, 0);
        b.into_nal(0x68)
    }

    /// Encode a key (IDR) or P picture. Returns its NAL unit and the decoded picture.
    /// The first picture is always a key picture.
    pub fn encode(&mut self, rgb: &[u8], idr_id: u32, key: bool) -> (Vec<u8>, Frame) {
        let (w, h) = (self.width, self.height);
        let (mw, mh) = self.macroblocks();
        let source = to_yuv(rgb, w, h);
        let mut luma = Plane::new(&source.y, w, h, mw * 16, mh * 16);
        let mut chroma = [&source.u, &source.v].map(|c| Plane::new(c, w / 2, h / 2, mw * 8, mh * 8));
        let reference = self.reference.take().filter(|_| !key);
        self.frame_num = if reference.is_some() { (self.frame_num + 1) % 16 } else { 0 };

        let mut b = Bits::default();
        b.ue(0); // first macroblock
        b.ue(if reference.is_some() { 5 } else { 7 }); // P or I slice
        b.ue(0); // pps id
        b.put(4, self.frame_num);
        if reference.is_some() {
            b.put(3, 0); // default reference count and order, sliding window marking
        } else {
            b.ue(idr_id);
            b.put(2, 0); // reference marking
        }
        b.se(self.qp as i32 - 26);
        b.ue(1); // no deblocking
        // Error allowed per 4x4 block before a macroblock is coded again: a quarter step per pixel.
        let limit = (4.0 * 0.625 * 2f32.powf(self.qp as f32 / 6.0)) as i32;
        let mut run = 0;
        for my in 0..mh {
            for mx in 0..mw {
                if let Some(r) = &reference {
                    let (x, y) = (mx * 8, my * 8);
                    if luma.unchanged(&r[0], mx * 16, my * 16, 16, limit)
                        && chroma[0].unchanged(&r[1], x, y, 8, limit)
                        && chroma[1].unchanged(&r[2], x, y, 8, limit)
                    {
                        luma.copy(&r[0], mx * 16, my * 16, 16);
                        chroma[0].copy(&r[1], x, y, 8);
                        chroma[1].copy(&r[2], x, y, 8);
                        run += 1;
                        continue;
                    }
                    b.ue(run);
                    run = 0;
                }
                // Intra types are numbered after the five inter types in a P slice.
                let first_type = if reference.is_some() { 5 } else { 0 };
                self.macroblock(&mut b, &mut luma, &mut chroma, mx, my, first_type);
            }
        }
        if run > 0 {
            b.ue(run);
        }
        let decoded = Frame {
            y: luma.crop(w, h),
            u: chroma[0].crop(w / 2, h / 2),
            v: chroma[1].crop(w / 2, h / 2),
        };
        let header = if reference.is_some() { 0x41 } else { 0x65 };
        let [u, v] = chroma;
        self.reference = Some([luma.decoded, u.decoded, v.decoded]);
        (b.into_nal(header), decoded)
    }

    fn macroblock(
        &self,
        b: &mut Bits,
        luma: &mut Plane,
        chroma: &mut [Plane; 2],
        mx: usize,
        my: usize,
        first_type: u32,
    ) {
        let qp = self.qp;
        let (x, y) = (mx * 16, my * 16);
        let (mode, prediction) = predict_luma(luma, x, y);
        // Position of luma block `n` in coding order.
        let place = |n: usize| ((n & 1) | ((n >> 1) & 2), ((n >> 1) & 1) | ((n >> 2) & 2));

        let mut ac = [[0i32; 15]; 16];
        let mut dc = [0i32; 16]; // raster order of the blocks
        for n in 0..16 {
            let (bx, by) = place(n);
            let coefficients = forward(luma.residual(x, y, 16, &prediction, bx, by));
            dc[by * 4 + bx] = coefficients[0];
            ac[n] = ac_levels(&coefficients, qp);
        }
        let (m, shift) = ((qp % 6) as usize, 15 + qp / 6);
        let dc_levels = hadamard(dc).map(|v| quantise(v / 2, MF[m][0], 2 * ((1 << shift) / 3), shift + 1));
        let scale = 16 * V[m][0];
        let dc_decoded = hadamard(dc_levels).map(|f| {
            if qp >= 36 {
                (f * scale) << (qp / 6 - 6)
            } else {
                (f * scale + (1 << (5 - qp / 6))) >> (6 - qp / 6)
            }
        });
        let luma_coded = ac.iter().flatten().any(|&l| l != 0);
        for n in 0..16 {
            let (bx, by) = place(n);
            let r = rebuild(dc_decoded[by * 4 + bx], &ac[n], qp);
            luma.store(x, y, 16, &prediction, bx, by, r);
        }

        // Chroma: one prediction mode for both planes.
        let (cx, cy) = (mx * 8, my * 8);
        let mut best: Option<(i32, u32, [Vec<i32>; 2])> = None;
        for mode in 0..3 {
            let (Some(u), Some(v)) = (predict_chroma(&chroma[0], cx, cy, mode), predict_chroma(&chroma[1], cx, cy, mode))
            else {
                continue;
            };
            let cost = chroma[0].cost(cx, cy, 8, &u) + chroma[1].cost(cx, cy, 8, &v);
            if best.as_ref().map_or(true, |b| cost < b.0) {
                best = Some((cost, mode, [u, v]));
            }
        }
        let (_, chroma_mode, predictions) = best.expect("DC prediction always exists");
        let qpc = if qp < 30 { qp } else { CHROMA_QP[(qp - 30) as usize] };
        let (mc, shiftc) = ((qpc % 6) as usize, 15 + qpc / 6);
        let mut c_dc = [[0i32; 4]; 2];
        let mut c_ac = [[[0i32; 15]; 4]; 2];
        for k in 0..2 {
            let mut raw = [0; 4];
            for n in 0..4 {
                let coefficients = forward(chroma[k].residual(cx, cy, 8, &predictions[k], n % 2, n / 2));
                raw[n] = coefficients[0];
                c_ac[k][n] = ac_levels(&coefficients, qpc);
            }
            c_dc[k] = hadamard2(raw).map(|v| quantise(v, MF[mc][0], 2 * ((1 << shiftc) / 3), shiftc + 1));
            let decoded = hadamard2(c_dc[k]).map(|f| ((f * 16 * V[mc][0]) << (qpc / 6)) >> 5);
            for n in 0..4 {
                let r = rebuild(decoded[n], &c_ac[k][n], qpc);
                chroma[k].store(cx, cy, 8, &predictions[k], n % 2, n / 2, r);
            }
        }
        let cbp = if c_ac.iter().flatten().flatten().any(|&l| l != 0) {
            2
        } else if c_dc.iter().flatten().any(|&l| l != 0) {
            1
        } else {
            0
        };

        b.ue(first_type + 1 + mode + 4 * cbp + if luma_coded { 12 } else { 0 });
        b.ue(chroma_mode);
        b.se(0); // qp delta
        let scan: [i32; 16] = std::array::from_fn(|i| dc_levels[ZIGZAG[i]]);
        cavlc::block(b, &scan, luma.nc(mx * 4, my * 4));
        let stride = luma.width / 4;
        for n in 0..16 {
            let (bx, by) = place(n);
            let (gx, gy) = (mx * 4 + bx, my * 4 + by);
            if luma_coded {
                cavlc::block(b, &ac[n], luma.nc(gx, gy));
            }
            luma.counts[gy * stride + gx] = count(&ac[n]);
        }
        if cbp > 0 {
            for k in 0..2 {
                cavlc::block(b, &c_dc[k], -1);
            }
        }
        for k in 0..2 {
            let stride = chroma[k].width / 4;
            for n in 0..4 {
                let (gx, gy) = (mx * 2 + n % 2, my * 2 + n / 2);
                if cbp == 2 {
                    cavlc::block(b, &c_ac[k][n], chroma[k].nc(gx, gy));
                }
                chroma[k].counts[gy * stride + gx] = count(&c_ac[k][n]);
            }
        }
    }
}

//! JPEG decoder: baseline and progressive Huffman, grey or YCbCr, 8 bits.

use crate::texture::TextureData;

const MAX_PIXELS: usize = 4096 * 4096;

/// Position in the block of the k-th coefficient.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28,
    35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

#[derive(Default, Clone)]
struct Huffman {
    counts: [u16; 17],
    symbols: Vec<u8>,
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    hold: u32,
    left: u32,
}

impl Bits<'_> {
    /// Zeros are fed once a marker or the end is reached.
    fn bit(&mut self) -> u32 {
        if self.left == 0 {
            let mut byte = 0;
            match self.data.get(self.at..) {
                Some([0xff, 0, ..]) => {
                    byte = 0xff;
                    self.at += 2;
                }
                Some([0xff, ..]) | Some([]) | None => {}
                Some([b, ..]) => {
                    byte = *b;
                    self.at += 1;
                }
            }
            self.hold = byte as u32;
            self.left = 8;
        }
        self.left -= 1;
        (self.hold >> self.left) & 1
    }

    fn take(&mut self, n: u32) -> i32 {
        (0..n).fold(0, |v, _| (v << 1) | self.bit() as i32)
    }

    /// A value of `n` bits in JPEG's signed form.
    fn signed(&mut self, n: u32) -> i32 {
        let v = self.take(n);
        if n > 0 && v < 1 << (n - 1) {
            v - (1 << n) + 1
        } else {
            v
        }
    }

    fn decode(&mut self, table: &Huffman) -> Result<u8, String> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for length in 1..17 {
            code |= self.bit() as i32;
            let count = table.counts[length] as i32;
            if code - first < count {
                return table.symbols.get((index + code - first) as usize).copied().ok_or_else(|| "jpeg: bad code".into());
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("jpeg: bad code".into())
    }

    /// Skips to just after the next restart marker.
    fn restart(&mut self) {
        self.left = 0;
        while let Some(pair) = self.data.get(self.at..self.at + 2) {
            if pair[0] == 0xff && (0xd0..=0xd7).contains(&pair[1]) {
                self.at += 2;
                return;
            }
            self.at += 1;
        }
    }
}

#[derive(Default)]
struct Component {
    id: u8,
    h: usize,
    v: usize,
    quant: usize,
    /// Blocks that hold the component's own pixels.
    wide: usize,
    high: usize,
    /// Blocks stored per row, padded to whole MCUs.
    stride: usize,
    blocks: Vec<[i32; 64]>,
}

/// One component's part in a scan.
struct Member {
    component: usize,
    dc: usize,
    ac: usize,
}

struct Scan {
    start: usize,
    end: usize,
    high: u32,
    low: u32,
}

struct Decoder {
    width: usize,
    height: usize,
    progressive: bool,
    components: Vec<Component>,
    quant: [[i32; 64]; 4],
    dc: [Huffman; 4],
    ac: [Huffman; 4],
    restart: usize,
}

fn be16(d: &[u8], at: usize) -> Result<usize, String> {
    let s = d.get(at..at + 2).ok_or("jpeg: truncated")?;
    Ok(u16::from_be_bytes([s[0], s[1]]) as usize)
}

impl Decoder {
    fn frame(&mut self, s: &[u8]) -> Result<(), String> {
        if !self.components.is_empty() || s.first() != Some(&8) {
            return Err("jpeg: unsupported frame".into());
        }
        self.height = be16(s, 1)?;
        self.width = be16(s, 3)?;
        let count = *s.get(5).ok_or("jpeg: truncated")? as usize;
        if self.width == 0 || self.height == 0 || self.width * self.height > MAX_PIXELS || (count != 1 && count != 3) {
            return Err("jpeg: unsupported size or colours".into());
        }
        let list = s.get(6..6 + count * 3).ok_or("jpeg: truncated")?;
        for c in list.chunks(3) {
            let (h, v) = ((c[1] >> 4) as usize, (c[1] & 15) as usize);
            if !(1..=4).contains(&h) || !(1..=4).contains(&v) || c[2] > 3 {
                return Err("jpeg: bad sampling".into());
            }
            self.components.push(Component { id: c[0], h, v, quant: c[2] as usize, ..Default::default() });
        }
        let (hmax, vmax) = self.largest();
        let (across, down) = (self.width.div_ceil(8 * hmax), self.height.div_ceil(8 * vmax));
        for c in &mut self.components {
            c.wide = (self.width * c.h).div_ceil(hmax).div_ceil(8);
            c.high = (self.height * c.v).div_ceil(vmax).div_ceil(8);
            c.stride = across * c.h;
            c.blocks = vec![[0; 64]; c.stride * down * c.v];
        }
        Ok(())
    }

    fn largest(&self) -> (usize, usize) {
        (self.components.iter().map(|c| c.h).max().unwrap_or(1), self.components.iter().map(|c| c.v).max().unwrap_or(1))
    }

    fn tables(&mut self, marker: u8, mut s: &[u8]) -> Result<(), String> {
        while let Some((&head, rest)) = s.split_first() {
            let id = (head & 15) as usize;
            if id > 3 {
                return Err("jpeg: bad table".into());
            }
            if marker == 0xdb {
                let size = if head >> 4 == 0 { 1 } else { 2 };
                let values = rest.get(..64 * size).ok_or("jpeg: truncated")?;
                for (k, v) in values.chunks(size).enumerate() {
                    self.quant[id][ZIGZAG[k]] = v.iter().fold(0, |a, &b| (a << 8) | b as i32);
                }
                s = &rest[64 * size..];
            } else {
                let lengths = rest.get(..16).ok_or("jpeg: truncated")?;
                let total: usize = lengths.iter().map(|&n| n as usize).sum();
                let mut table = Huffman { counts: [0; 17], symbols: rest.get(16..16 + total).ok_or("jpeg: truncated")?.to_vec() };
                for (i, &n) in lengths.iter().enumerate() {
                    table.counts[i + 1] = n as u16;
                }
                if head >> 4 == 0 {
                    self.dc[id] = table;
                } else {
                    self.ac[id] = table;
                }
                s = &rest[16 + total..];
            }
        }
        Ok(())
    }

    /// Decodes one scan and returns how many bytes it used.
    fn scan(&mut self, header: &[u8], data: &[u8]) -> Result<usize, String> {
        let count = *header.first().ok_or("jpeg: truncated")? as usize;
        let list = header.get(1..1 + count * 2 + 3).ok_or("jpeg: truncated")?;
        let mut members = Vec::new();
        for m in list[..count * 2].chunks(2) {
            let component = self.components.iter().position(|c| c.id == m[0]).ok_or("jpeg: unknown component")?;
            let (dc, ac) = ((m[1] >> 4) as usize, (m[1] & 15) as usize);
            if dc > 3 || ac > 3 {
                return Err("jpeg: bad table".into());
            }
            members.push(Member { component, dc, ac });
        }
        let tail = &list[count * 2..];
        let mut scan = Scan { start: tail[0] as usize, end: tail[1] as usize, high: (tail[2] >> 4) as u32, low: (tail[2] & 15) as u32 };
        if !self.progressive {
            scan = Scan { start: 0, end: 63, high: 0, low: 0 };
        }
        if count == 0 || scan.end > 63 || scan.start > scan.end || scan.low > 13 || (self.progressive && scan.start > 0 && count != 1) {
            return Err("jpeg: bad scan".into());
        }
        let single = count == 1;
        let (across, down) = if single {
            let c = &self.components[members[0].component];
            (c.wide, c.high)
        } else {
            let (hmax, vmax) = self.largest();
            (self.width.div_ceil(8 * hmax), self.height.div_ceil(8 * vmax))
        };
        let mut bits = Bits { data, at: 0, hold: 0, left: 0 };
        let mut previous = [0i32; 3];
        let mut run = 0u32;
        for unit in 0..across * down {
            if self.restart > 0 && unit > 0 && unit % self.restart == 0 {
                bits.restart();
                previous = [0; 3];
                run = 0;
            }
            let (x, y) = (unit % across, unit / across);
            for m in &members {
                let c = &mut self.components[m.component];
                let (h, v) = if single { (1, 1) } else { (c.h, c.v) };
                for by in 0..v {
                    for bx in 0..h {
                        let block = c.blocks.get_mut((y * v + by) * c.stride + x * h + bx).ok_or("jpeg: bad layout")?;
                        if scan.start == 0 {
                            if scan.high == 0 {
                                let size = bits.decode(&self.dc[m.dc])? as u32;
                                if size > 15 {
                                    return Err("jpeg: bad DC".into());
                                }
                                previous[m.component] = previous[m.component].wrapping_add(bits.signed(size));
                                block[0] = previous[m.component] << scan.low;
                            } else if bits.bit() == 1 {
                                block[0] |= 1 << scan.low;
                            }
                        }
                        if scan.end > 0 {
                            let table = &self.ac[m.ac];
                            if scan.high == 0 {
                                first(&mut bits, table, block, &scan, &mut run)?;
                            } else {
                                refine(&mut bits, table, block, &scan, &mut run)?;
                            }
                        }
                    }
                }
            }
        }
        Ok(bits.at)
    }

    fn image(&self) -> TextureData {
        let cos: [[f32; 8]; 8] = std::array::from_fn(|x| {
            std::array::from_fn(|u| {
                let scale = if u == 0 { std::f32::consts::FRAC_1_SQRT_2 } else { 1.0 };
                0.5 * scale * (((2 * x + 1) * u) as f32 * std::f32::consts::PI / 16.0).cos()
            })
        });
        let planes: Vec<Vec<u8>> = self
            .components
            .iter()
            .map(|c| {
                let width = c.stride * 8;
                let mut plane = vec![0u8; c.blocks.len() * 64];
                for (i, block) in c.blocks.iter().enumerate() {
                    let q = &self.quant[c.quant];
                    let f: [f32; 64] = std::array::from_fn(|k| block[k] as f32 * q[k] as f32);
                    let mut rows = [0.0f32; 64];
                    for v in 0..8 {
                        for x in 0..8 {
                            rows[v * 8 + x] = (0..8).map(|u| cos[x][u] * f[v * 8 + u]).sum();
                        }
                    }
                    let (left, top) = (i % c.stride * 8, i / c.stride * 8);
                    for y in 0..8 {
                        for x in 0..8 {
                            let value: f32 = (0..8).map(|v| cos[y][v] * rows[v * 8 + x]).sum();
                            plane[(top + y) * width + left + x] = (value + 128.5).clamp(0.0, 255.0) as u8;
                        }
                    }
                }
                plane
            })
            .collect();
        let (hmax, vmax) = self.largest();
        let mut rgba = Vec::with_capacity(self.width * self.height * 4);
        for y in 0..self.height {
            for x in 0..self.width {
                // Subsampled planes are blended between pixel centres, as libjpeg does.
                let at = |i: usize| {
                    let c = &self.components[i];
                    let row = c.stride * 8;
                    let axis = |p: usize, factor: usize, most: usize, size: usize| {
                        let s = ((p as f32 + 0.5) * factor as f32 / most as f32 - 0.5).max(0.0);
                        (s as usize, (s as usize + 1).min((size * factor).div_ceil(most) - 1), s.fract())
                    };
                    let (x0, x1, fx) = axis(x, c.h, hmax, self.width);
                    let (y0, y1, fy) = axis(y, c.v, vmax, self.height);
                    let p = |x: usize, y: usize| planes[i][y * row + x] as f32;
                    let top = p(x0, y0) + (p(x1, y0) - p(x0, y0)) * fx;
                    let bottom = p(x0, y1) + (p(x1, y1) - p(x0, y1)) * fx;
                    top + (bottom - top) * fy
                };
                let luma = at(0);
                let rgb = if self.components.len() == 3 {
                    let (cb, cr) = (at(1) - 128.0, at(2) - 128.0);
                    [luma + 1.402 * cr, luma - 0.344136 * cb - 0.714136 * cr, luma + 1.772 * cb]
                } else {
                    [luma; 3]
                };
                rgba.extend(rgb.map(|v| (v + 0.5).clamp(0.0, 255.0) as u8));
                rgba.push(255);
            }
        }
        TextureData { width: self.width as u32, height: self.height as u32, rgba }
    }
}

/// First pass over the AC coefficients (the only one in a baseline file).
fn first(bits: &mut Bits, table: &Huffman, block: &mut [i32; 64], scan: &Scan, run: &mut u32) -> Result<(), String> {
    if *run > 0 {
        *run -= 1;
        return Ok(());
    }
    let mut k = scan.start.max(1);
    while k <= scan.end {
        let symbol = bits.decode(table)?;
        let (zeros, size) = ((symbol >> 4) as u32, (symbol & 15) as u32);
        if size == 0 {
            if zeros < 15 {
                // This block ends here, and `run` more after it.
                *run = (1 << zeros) - 1 + bits.take(zeros) as u32;
                break;
            }
            k += 16;
            continue;
        }
        k += zeros as usize;
        if k > scan.end {
            return Err("jpeg: bad AC".into());
        }
        block[ZIGZAG[k]] = bits.signed(size) << scan.low;
        k += 1;
    }
    Ok(())
}

/// Adds one more bit of precision to a progressive block.
fn refine(bits: &mut Bits, table: &Huffman, block: &mut [i32; 64], scan: &Scan, run: &mut u32) -> Result<(), String> {
    let bit = 1 << scan.low;
    let correct = |bits: &mut Bits, value: &mut i32| {
        if bits.bit() == 1 && *value & bit == 0 {
            *value += if *value > 0 { bit } else { -bit };
        }
    };
    let mut k = scan.start.max(1);
    if *run == 0 {
        while k <= scan.end {
            let symbol = bits.decode(table)?;
            let (mut zeros, size) = ((symbol >> 4) as u32, symbol & 15);
            let mut new = 0;
            if size == 0 {
                if zeros < 15 {
                    *run = (1 << zeros) + bits.take(zeros) as u32;
                    break;
                }
            } else {
                new = if bits.bit() == 1 { bit } else { -bit };
            }
            // Old coefficients get a correction bit; only zeros are counted.
            while k <= scan.end {
                let value = &mut block[ZIGZAG[k]];
                if *value != 0 {
                    correct(bits, value);
                } else if zeros == 0 {
                    break;
                } else {
                    zeros -= 1;
                }
                k += 1;
            }
            if new != 0 && k <= scan.end {
                block[ZIGZAG[k]] = new;
            }
            k += 1;
        }
    }
    if *run > 0 {
        while k <= scan.end {
            let value = &mut block[ZIGZAG[k]];
            if *value != 0 {
                correct(bits, value);
            }
            k += 1;
        }
        *run -= 1;
    }
    Ok(())
}

pub fn decode(file: &[u8]) -> Result<TextureData, String> {
    if !file.starts_with(&[0xff, 0xd8]) {
        return Err("jpeg: not a JPEG".into());
    }
    let mut d = Decoder {
        width: 0,
        height: 0,
        progressive: false,
        components: Vec::new(),
        quant: [[0; 64]; 4],
        dc: Default::default(),
        ac: Default::default(),
        restart: 0,
    };
    let mut at = 2;
    let mut scanned = false;
    while at + 2 <= file.len() {
        // Anything that is not a marker is padding.
        if file[at] != 0xff || file[at + 1] == 0xff || file[at + 1] == 0 {
            at += 1;
            continue;
        }
        let marker = file[at + 1];
        at += 2;
        if marker == 0xd9 {
            break;
        }
        if (0xd0..=0xd8).contains(&marker) || marker == 1 {
            continue;
        }
        let length = be16(file, at)?;
        let segment = file.get(at + 2..at + length.max(2)).ok_or("jpeg: truncated")?;
        at += length.max(2);
        match marker {
            0xc0..=0xc2 => {
                d.progressive = marker == 0xc2;
                d.frame(segment)?;
            }
            0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => return Err("jpeg: unsupported kind".into()),
            0xc4 | 0xdb => d.tables(marker, segment)?,
            0xdd => d.restart = be16(segment, 0)?,
            0xda => {
                if d.components.is_empty() {
                    return Err("jpeg: scan before frame".into());
                }
                at += d.scan(segment, &file[at..])?;
                scanned = true;
            }
            _ => {}
        }
    }
    if !scanned {
        return Err("jpeg: no image".into());
    }
    Ok(d.image())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grey 8x8 block whose only coefficient is a DC of `dc` steps of 8.
    fn flat(dc: u8) -> Vec<u8> {
        let mut f = vec![0xff, 0xd8, 0xff, 0xdb, 0, 67, 0];
        f.extend([8; 64]);
        f.extend([0xff, 0xc0, 0, 11, 8, 0, 8, 0, 8, 1, 1, 0x11, 0]);
        // DC: the one code "0" means a 7-bit value. AC: "0" ends the block.
        for (class, symbol) in [(0x00, 7), (0x10, 0)] {
            f.extend([0xff, 0xc4, 0, 20, class, 1]);
            f.extend([0; 15]);
            f.push(symbol);
        }
        f.extend([0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0]);
        // Code 0, then seven value bits, then code 0 for the end of block.
        f.extend([dc & 0x7f, 0x7f, 0xff, 0xd9]);
        f
    }

    #[test]
    fn decodes_a_flat_block() {
        let t = decode(&flat(100)).unwrap();
        assert_eq!((t.width, t.height), (8, 8));
        assert!(t.rgba.chunks(4).all(|p| p == [228, 228, 228, 255]), "{:?}", &t.rgba[..4]);
    }

    #[test]
    fn broken_files_are_errors() {
        assert!(decode(b"nothing").is_err());
        assert!(decode(&flat(100)[..80]).is_err());
    }
}

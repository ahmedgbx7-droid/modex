//! Minimal PNG decoder (with its own inflate) producing RGBA8.
//! Supports every colour type at 8 or 16 bits, and 1/2/4-bit palette or grey.
//! Interlaced files are rejected.

use crate::texture::TextureData;

const MAX_SIDE: u32 = 8192;

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    hold: u32,
    count: u32,
}

impl Bits<'_> {
    fn take(&mut self, n: u32) -> Result<u32, String> {
        while self.count < n {
            let byte = *self.data.get(self.pos).ok_or("deflate: truncated")?;
            self.pos += 1;
            self.hold |= (byte as u32) << self.count;
            self.count += 8;
        }
        let value = self.hold & ((1u32 << n) - 1);
        self.hold >>= n;
        self.count -= n;
        Ok(value)
    }
}

/// Canonical Huffman table: codes per length, then symbols in code order.
struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Self {
        let mut counts = [0u16; 16];
        for &l in lengths {
            counts[l as usize] += 1;
        }
        counts[0] = 0;
        let mut offsets = [0u16; 16];
        for i in 1..16 {
            offsets[i] = offsets[i - 1] + counts[i - 1];
        }
        let mut symbols = vec![0u16; lengths.len()];
        for (symbol, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbols[offsets[l as usize] as usize] = symbol as u16;
                offsets[l as usize] += 1;
            }
        }
        Huffman { counts, symbols }
    }

    fn decode(&self, bits: &mut Bits) -> Result<u16, String> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for length in 1..16 {
            code |= bits.take(1)? as i32;
            let count = self.counts[length] as i32;
            if code - first < count {
                return Ok(self.symbols[(index + code - first) as usize]);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("deflate: bad code".into())
    }
}

const LENGTH_BASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LENGTH_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DIST_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

/// Raw deflate, stopping with an error past `limit` bytes of output.
fn inflate(data: &[u8], limit: usize) -> Result<Vec<u8>, String> {
    let mut bits = Bits { data, pos: 0, hold: 0, count: 0 };
    let mut out = Vec::new();
    loop {
        let last = bits.take(1)? == 1;
        match bits.take(2)? {
            0 => {
                bits.hold = 0;
                bits.count = 0;
                let head = data.get(bits.pos..bits.pos + 4).ok_or("deflate: truncated")?;
                let len = u16::from_le_bytes([head[0], head[1]]) as usize;
                let start = bits.pos + 4;
                out.extend_from_slice(data.get(start..start + len).ok_or("deflate: truncated")?);
                bits.pos = start + len;
            }
            kind @ (1 | 2) => {
                let (literal, distance) = if kind == 1 { fixed() } else { dynamic(&mut bits)? };
                loop {
                    let symbol = literal.decode(&mut bits)? as usize;
                    if symbol < 256 {
                        out.push(symbol as u8);
                    } else if symbol == 256 {
                        break;
                    } else {
                        let i = symbol - 257;
                        if i >= 29 {
                            return Err("deflate: bad length".into());
                        }
                        let len = LENGTH_BASE[i] as usize + bits.take(LENGTH_EXTRA[i] as u32)? as usize;
                        let d = distance.decode(&mut bits)? as usize;
                        if d >= 30 {
                            return Err("deflate: bad distance".into());
                        }
                        let back = DIST_BASE[d] as usize + bits.take(DIST_EXTRA[d] as u32)? as usize;
                        if back > out.len() {
                            return Err("deflate: distance too far".into());
                        }
                        for _ in 0..len {
                            out.push(out[out.len() - back]);
                        }
                    }
                    if out.len() > limit {
                        return Err("deflate: too much data".into());
                    }
                }
            }
            _ => return Err("deflate: bad block".into()),
        }
        if out.len() > limit {
            return Err("deflate: too much data".into());
        }
        if last {
            return Ok(out);
        }
    }
}

fn fixed() -> (Huffman, Huffman) {
    let mut lengths = [8u8; 288];
    lengths[144..256].fill(9);
    lengths[256..280].fill(7);
    (Huffman::new(&lengths), Huffman::new(&[5u8; 30]))
}

fn dynamic(bits: &mut Bits) -> Result<(Huffman, Huffman), String> {
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let literals = bits.take(5)? as usize + 257;
    let distances = bits.take(5)? as usize + 1;
    let codes = bits.take(4)? as usize + 4;
    let mut code_lengths = [0u8; 19];
    for &i in ORDER.iter().take(codes) {
        code_lengths[i] = bits.take(3)? as u8;
    }
    let code = Huffman::new(&code_lengths);
    let mut lengths = Vec::with_capacity(literals + distances);
    while lengths.len() < literals + distances {
        let (value, repeat) = match code.decode(bits)? {
            s @ 0..=15 => (s as u8, 1),
            16 => (*lengths.last().ok_or("deflate: bad repeat")?, bits.take(2)? + 3),
            17 => (0, bits.take(3)? + 3),
            _ => (0, bits.take(7)? + 11),
        };
        lengths.extend(std::iter::repeat(value).take(repeat as usize));
    }
    if lengths.len() != literals + distances {
        return Err("deflate: bad lengths".into());
    }
    Ok((Huffman::new(&lengths[..literals]), Huffman::new(&lengths[literals..])))
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i32 + b as i32 - c as i32;
    let (pa, pb, pc) = ((p - a as i32).abs(), (p - b as i32).abs(), (p - c as i32).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

pub fn decode(file: &[u8]) -> Result<TextureData, String> {
    if !file.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("not a PNG".into());
    }
    let be = |b: &[u8]| u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
    let (mut header, mut palette, mut alpha, mut packed) = (None, Vec::new(), Vec::new(), Vec::new());
    let mut at = 8;
    while at + 8 <= file.len() {
        let len = be(&file[at..]) as usize;
        let kind = &file[at + 4..at + 8];
        let body = file.get(at + 8..(at + 8).saturating_add(len)).ok_or("png: truncated chunk")?;
        match kind {
            b"IHDR" if len == 13 => header = Some((be(body), be(&body[4..]), body[8], body[9], body[12])),
            b"PLTE" => palette = body.to_vec(),
            b"tRNS" => alpha = body.to_vec(),
            b"IDAT" => packed.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        at += len + 12;
    }
    let (width, height, depth, colour, interlace) = header.ok_or("png: no header")?;
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err("png: bad size".into());
    }
    if interlace != 0 {
        return Err("png: interlaced is not supported".into());
    }
    let channels = match colour {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return Err("png: bad colour type".into()),
    };
    let valid = match depth {
        8 => true,
        16 => colour != 3,
        1 | 2 | 4 => colour == 0 || colour == 3,
        _ => false,
    };
    if !valid {
        return Err("png: bad bit depth".into());
    }
    let (w, h) = (width as usize, height as usize);
    let row = (w * channels * depth as usize + 7) / 8;
    let step = (channels * depth as usize / 8).max(1);
    if packed.len() < 2 {
        return Err("png: no image data".into());
    }
    // Skip the two-byte zlib header.
    let mut raw = inflate(&packed[2..], (row + 1) * h)?;
    if raw.len() != (row + 1) * h {
        return Err("png: wrong data size".into());
    }
    let mut pixels = vec![0u8; row * h];
    for y in 0..h {
        let filter = raw[y * (row + 1)];
        let line = &mut raw[y * (row + 1) + 1..(y + 1) * (row + 1)];
        for x in 0..row {
            let a = if x >= step { line[x - step] } else { 0 };
            let b = if y > 0 { pixels[(y - 1) * row + x] } else { 0 };
            let c = if y > 0 && x >= step { pixels[(y - 1) * row + x - step] } else { 0 };
            line[x] = line[x].wrapping_add(match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((a as u16 + b as u16) / 2) as u8,
                4 => paeth(a, b, c),
                _ => return Err("png: bad filter".into()),
            });
        }
        pixels[y * row..(y + 1) * row].copy_from_slice(line);
    }
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let line = &pixels[y * row..(y + 1) * row];
        for x in 0..w {
            let sample = |c: usize| -> u8 {
                match depth {
                    16 => line[(x * channels + c) * 2],
                    8 => line[x * channels + c],
                    _ => {
                        let bit = x * depth as usize;
                        let v = (line[bit / 8] >> (8 - depth as usize - bit % 8)) & ((1 << depth) - 1);
                        if colour == 3 {
                            v
                        } else {
                            v * (255 / ((1 << depth) - 1))
                        }
                    }
                }
            };
            rgba.extend_from_slice(&match colour {
                0 => [sample(0), sample(0), sample(0), 255],
                2 => [sample(0), sample(1), sample(2), 255],
                3 => {
                    let i = sample(0) as usize;
                    let p = palette.get(i * 3..i * 3 + 3).ok_or("png: bad palette index")?;
                    [p[0], p[1], p[2], alpha.get(i).copied().unwrap_or(255)]
                }
                4 => [sample(0), sample(0), sample(0), sample(1)],
                _ => [sample(0), sample(1), sample(2), sample(3)],
            });
        }
    }
    Ok(TextureData { width, height, rgba })
}

/// Writes RGBA as a PNG with stored (uncompressed) blocks.
pub fn encode(texture: &TextureData) -> Vec<u8> {
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend(kind);
        out.extend(data);
        let mut crc = !0u32;
        for &byte in &out[start..] {
            crc ^= byte as u32;
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
            }
        }
        out.extend((!crc).to_be_bytes());
    }
    let mut raw = Vec::new();
    for row in texture.rgba.chunks(texture.width as usize * 4) {
        raw.push(0);
        raw.extend(row);
    }
    let mut z = vec![0x78, 0x01];
    let blocks = raw.chunks(65535).count();
    for (i, block) in raw.chunks(65535).enumerate() {
        z.push((i + 1 == blocks) as u8);
        z.extend((block.len() as u16).to_le_bytes());
        z.extend((!(block.len() as u16)).to_le_bytes());
        z.extend(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &v in &raw {
        a = (a + v as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend(((b << 16) | a).to_be_bytes());
    let mut head = Vec::new();
    head.extend(texture.width.to_be_bytes());
    head.extend(texture.height.to_be_bytes());
    head.extend([8, 6, 0, 0, 0]);
    let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PNG around one stored deflate block. CRCs are not checked, so zero.
    pub(crate) fn stored(width: u32, height: u32, colour: u8, rows: &[u8]) -> Vec<u8> {
        let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |kind: &[u8], body: &[u8]| {
            file.extend((body.len() as u32).to_be_bytes());
            file.extend_from_slice(kind);
            file.extend_from_slice(body);
            file.extend([0; 4]);
        };
        let mut header = [width.to_be_bytes(), height.to_be_bytes()].concat();
        header.extend([8, colour, 0, 0, 0]);
        chunk(b"IHDR", &header);
        let len = rows.len() as u16;
        let mut z = vec![0x78, 0x01, 0x01];
        z.extend(len.to_le_bytes());
        z.extend((!len).to_le_bytes());
        z.extend_from_slice(rows);
        chunk(b"IDAT", &z);
        chunk(b"IEND", &[]);
        file
    }

    #[test]
    fn decodes_filtered_rgb() {
        // Row 1 uses Sub, row 2 uses Up.
        let t = decode(&stored(2, 2, 2, &[1, 10, 20, 30, 1, 1, 1, 2, 5, 5, 5, 0, 0, 0])).unwrap();
        assert_eq!(t.rgba, [10, 20, 30, 255, 11, 21, 31, 255, 15, 25, 35, 255, 11, 21, 31, 255]);
    }

    #[test]
    fn inflates_fixed_huffman_with_a_back_reference() {
        // zlib's raw deflate of "abcabcabc".
        assert_eq!(inflate(&[0x4b, 0x4c, 0x4a, 0x4e, 0x04, 0x23, 0x00], 9).unwrap(), b"abcabcabc");
    }

    #[test]
    fn rejects_broken_input() {
        assert!(decode(b"GIF89a").is_err());
        let file = stored(2, 2, 2, &[0; 14]);
        assert!(decode(&file[..30]).is_err());
    }
}

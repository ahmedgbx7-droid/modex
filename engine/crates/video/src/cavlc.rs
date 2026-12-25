//! Context-adaptive variable length coding of one residual block (spec 9.2).
use crate::bits::Bits;

// coeff_token, indexed by [nC class][4 * total + trailing ones].
const TOKEN_LEN: [[u8; 68]; 3] = [
    [
        1, 0, 0, 0, 6, 2, 0, 0, 8, 6, 3, 0, 9, 8, 7, 5, 10, 9, 8, 6, 11, 10, 9, 7, 13, 11, 10, 8, 13, 13, 11, 9,
        13, 13, 13, 10, 14, 14, 13, 11, 14, 14, 14, 13, 15, 15, 14, 14, 15, 15, 15, 14, 16, 15, 15, 15,
        16, 16, 16, 15, 16, 16, 16, 16, 16, 16, 16, 16,
    ],
    [
        2, 0, 0, 0, 6, 2, 0, 0, 6, 5, 3, 0, 7, 6, 6, 4, 8, 6, 6, 4, 8, 7, 7, 5, 9, 8, 8, 6, 11, 9, 9, 6,
        11, 11, 11, 7, 12, 11, 11, 9, 12, 12, 12, 11, 12, 12, 12, 11, 13, 13, 13, 12, 13, 13, 13, 13,
        13, 14, 13, 13, 14, 14, 14, 13, 14, 14, 14, 14,
    ],
    [
        4, 0, 0, 0, 6, 4, 0, 0, 6, 5, 4, 0, 6, 5, 5, 4, 7, 5, 5, 4, 7, 5, 5, 4, 7, 6, 6, 4, 7, 6, 6, 4,
        8, 7, 7, 5, 8, 8, 7, 6, 9, 8, 8, 7, 9, 9, 8, 8, 9, 9, 9, 8, 10, 9, 9, 9, 10, 10, 10, 10,
        10, 10, 10, 10, 10, 10, 10, 10,
    ],
];
const TOKEN_BITS: [[u8; 68]; 3] = [
    [
        1, 0, 0, 0, 5, 1, 0, 0, 7, 4, 1, 0, 7, 6, 5, 3, 7, 6, 5, 3, 7, 6, 5, 4, 15, 6, 5, 4, 11, 14, 5, 4,
        8, 10, 13, 4, 15, 14, 9, 4, 11, 10, 13, 12, 15, 14, 9, 12, 11, 10, 13, 8, 15, 1, 9, 12,
        11, 14, 13, 8, 7, 10, 9, 12, 4, 6, 5, 8,
    ],
    [
        3, 0, 0, 0, 11, 2, 0, 0, 7, 7, 3, 0, 7, 10, 9, 5, 7, 6, 5, 4, 4, 6, 5, 6, 7, 6, 5, 8, 15, 6, 5, 4,
        11, 14, 13, 4, 15, 10, 9, 4, 11, 14, 13, 12, 8, 10, 9, 8, 15, 14, 13, 12, 11, 10, 9, 12,
        7, 11, 6, 8, 9, 8, 10, 1, 7, 6, 5, 4,
    ],
    [
        15, 0, 0, 0, 15, 14, 0, 0, 11, 15, 13, 0, 8, 12, 14, 12, 15, 10, 11, 11, 11, 8, 9, 10, 9, 14, 13, 9,
        8, 10, 9, 8, 15, 14, 13, 13, 11, 14, 10, 12, 15, 10, 13, 12, 11, 14, 9, 12, 8, 10, 13, 8,
        13, 7, 9, 12, 9, 12, 11, 10, 5, 8, 7, 6, 1, 4, 3, 2,
    ],
];
const DC_TOKEN_LEN: [u8; 20] = [2, 0, 0, 0, 6, 1, 0, 0, 6, 6, 3, 0, 6, 7, 7, 6, 6, 8, 8, 7];
const DC_TOKEN_BITS: [u8; 20] = [1, 0, 0, 0, 7, 1, 0, 0, 4, 6, 1, 0, 3, 3, 2, 5, 2, 3, 2, 0];

const ZEROS_LEN: [&[u8]; 15] = [
    &[1, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 9],
    &[3, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 6, 6, 6, 6],
    &[4, 3, 3, 3, 4, 4, 3, 3, 4, 5, 5, 6, 5, 6],
    &[5, 3, 4, 4, 3, 3, 3, 4, 3, 4, 5, 5, 5],
    &[4, 4, 4, 3, 3, 3, 3, 3, 4, 5, 4, 5],
    &[6, 5, 3, 3, 3, 3, 3, 3, 4, 3, 6],
    &[6, 5, 3, 3, 3, 2, 3, 4, 3, 6],
    &[6, 4, 5, 3, 2, 2, 3, 3, 6],
    &[6, 6, 4, 2, 2, 3, 2, 5],
    &[5, 5, 3, 2, 2, 2, 4],
    &[4, 4, 3, 3, 1, 3],
    &[4, 4, 2, 1, 3],
    &[3, 3, 1, 2],
    &[2, 2, 1],
    &[1, 1],
];
const ZEROS_BITS: [&[u8]; 15] = [
    &[1, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 1],
    &[7, 6, 5, 4, 3, 5, 4, 3, 2, 3, 2, 3, 2, 1, 0],
    &[5, 7, 6, 5, 4, 3, 4, 3, 2, 3, 2, 1, 1, 0],
    &[3, 7, 5, 4, 6, 5, 4, 3, 3, 2, 2, 1, 0],
    &[5, 4, 3, 7, 6, 5, 4, 3, 2, 1, 1, 0],
    &[1, 1, 7, 6, 5, 4, 3, 2, 1, 1, 0],
    &[1, 1, 5, 4, 3, 3, 2, 1, 1, 0],
    &[1, 1, 1, 3, 3, 2, 2, 1, 0],
    &[1, 0, 1, 3, 2, 1, 1, 1],
    &[1, 0, 1, 3, 2, 1, 1],
    &[0, 1, 1, 2, 1, 3],
    &[0, 1, 1, 1, 1],
    &[0, 1, 1, 1],
    &[0, 1, 1],
    &[0, 1],
];
const DC_ZEROS_LEN: [&[u8]; 3] = [&[1, 2, 3, 3], &[1, 2, 2], &[1, 1]];
const DC_ZEROS_BITS: [&[u8]; 3] = [&[1, 1, 1, 0], &[1, 1, 0], &[1, 0]];

const RUN_LEN: [&[u8]; 7] = [
    &[1, 1],
    &[1, 2, 2],
    &[2, 2, 2, 2],
    &[2, 2, 2, 3, 3],
    &[2, 2, 3, 3, 3, 3],
    &[2, 3, 3, 3, 3, 3, 3],
    &[3, 3, 3, 3, 3, 3, 3, 4, 5, 6, 7, 8, 9, 10, 11],
];
const RUN_BITS: [&[u8]; 7] = [
    &[1, 0],
    &[1, 1, 0],
    &[3, 2, 1, 0],
    &[3, 2, 1, 1, 0],
    &[3, 2, 3, 2, 1, 0],
    &[3, 0, 1, 3, 2, 5, 4],
    &[7, 6, 5, 4, 3, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1],
];

/// Write `levels` (scan order; 16, 15 or 4 long). `nc` is -1 for chroma DC.
pub fn block(out: &mut Bits, levels: &[i32], nc: i32) {
    let places: Vec<usize> = (0..levels.len()).rev().filter(|&i| levels[i] != 0).collect();
    let total = places.len();
    let ones = places.iter().take(3).take_while(|&&i| levels[i].abs() == 1).count();
    let token = 4 * total + ones;
    if nc < 0 {
        out.put(DC_TOKEN_LEN[token] as u32, DC_TOKEN_BITS[token] as u32);
    } else if nc >= 8 {
        out.put(6, if total == 0 { 3 } else { (((total - 1) << 2) | ones) as u32 });
    } else {
        let class = if nc < 2 { 0 } else if nc < 4 { 1 } else { 2 };
        out.put(TOKEN_LEN[class][token] as u32, TOKEN_BITS[class][token] as u32);
    }
    if total == 0 {
        return;
    }
    for &i in &places[..ones] {
        out.put(1, (levels[i] < 0) as u32);
    }
    let mut suffix = if total > 10 && ones < 3 { 1u32 } else { 0 };
    for (k, &i) in places.iter().enumerate().skip(ones) {
        let level = levels[i];
        let mut code = if level > 0 { 2 * level - 2 } else { -2 * level - 1 } as u32;
        if k == ones && ones < 3 {
            code -= 2;
        }
        // (zeros before the one, suffix value, suffix length)
        let (prefix, value, size) = if suffix == 0 {
            if code < 14 {
                (code, 0, 0)
            } else if code < 30 {
                (14, code - 14, 4)
            } else {
                (15, code - 30, 12)
            }
        } else if code < (15 << suffix) {
            (code >> suffix, code & ((1 << suffix) - 1), suffix)
        } else {
            (15, code - (15 << suffix), 12)
        };
        out.put(prefix, 0);
        out.put(1, 1);
        out.put(size, value);
        if suffix == 0 {
            suffix = 1;
        }
        if level.unsigned_abs() > (3 << (suffix - 1)) && suffix < 6 {
            suffix += 1;
        }
    }
    let mut zeros = places[0] + 1 - total;
    if total < levels.len() {
        let (lengths, codes) = if nc < 0 {
            (DC_ZEROS_LEN[total - 1], DC_ZEROS_BITS[total - 1])
        } else {
            (ZEROS_LEN[total - 1], ZEROS_BITS[total - 1])
        };
        out.put(lengths[zeros] as u32, codes[zeros] as u32);
    }
    for pair in places.windows(2) {
        if zeros == 0 {
            break;
        }
        let run = pair[0] - pair[1] - 1;
        let table = zeros.min(7) - 1;
        out.put(RUN_LEN[table][run] as u32, RUN_BITS[table][run] as u32);
        zeros -= run;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textbook_block() {
        // Richardson's worked example: 0,3,0,1,-1,-1,0,1,0... with nC = 0.
        let mut out = Bits::default();
        block(&mut out, &[0, 3, 0, 1, -1, -1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0], 0);
        // 0000100 011 1 0010 111 101 101, then the stop bit and padding.
        assert_eq!(out.into_nal(0)[1..], [0x08, 0xe5, 0xed, 0x80]);
    }

    #[test]
    fn prefix_codes_are_unambiguous() {
        let check = |codes: Vec<(u8, u8)>| {
            for (i, &(al, a)) in codes.iter().enumerate() {
                assert!(al == 0 || (a as u32) < (1u32 << al.min(31)));
                for (j, &(bl, b)) in codes.iter().enumerate() {
                    if i != j && al > 0 && bl >= al {
                        assert!((b as u32) >> (bl - al) != a as u32, "{i} prefixes {j}");
                    }
                }
            }
        };
        let zip = |l: &[u8], b: &[u8]| l.iter().copied().zip(b.iter().copied()).collect::<Vec<_>>();
        for c in 0..3 {
            check(zip(&TOKEN_LEN[c], &TOKEN_BITS[c]));
        }
        check(zip(&DC_TOKEN_LEN, &DC_TOKEN_BITS));
        for i in 0..15 {
            check(zip(ZEROS_LEN[i], ZEROS_BITS[i]));
        }
        for i in 0..3 {
            check(zip(DC_ZEROS_LEN[i], DC_ZEROS_BITS[i]));
        }
        for i in 0..7 {
            check(zip(RUN_LEN[i], RUN_BITS[i]));
        }
    }
}

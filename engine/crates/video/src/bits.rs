//! Bit writer with Exp-Golomb codes, and NAL unit wrapping.
#[derive(Default)]
pub struct Bits {
    bytes: Vec<u8>,
    current: u32,
    used: u32,
}

impl Bits {
    pub fn put(&mut self, length: u32, value: u32) {
        for i in (0..length).rev() {
            self.current = (self.current << 1) | ((value >> i) & 1);
            self.used += 1;
            if self.used == 8 {
                self.bytes.push(self.current as u8);
                self.current = 0;
                self.used = 0;
            }
        }
    }

    pub fn ue(&mut self, value: u32) {
        let code = value + 1;
        let length = 32 - code.leading_zeros();
        self.put(length - 1, 0);
        self.put(length, code);
    }

    pub fn se(&mut self, value: i32) {
        self.ue(if value > 0 { value as u32 * 2 - 1 } else { (-value) as u32 * 2 });
    }

    /// Add the trailing bits and return a NAL unit with start-code emulation removed.
    pub fn into_nal(mut self, header: u8) -> Vec<u8> {
        self.put(1, 1);
        while self.used != 0 {
            self.put(1, 0);
        }
        let mut out = vec![header];
        let mut zeros = 0;
        for b in self.bytes {
            if zeros >= 2 && b <= 3 {
                out.push(3);
                zeros = 0;
            }
            zeros = if b == 0 { zeros + 1 } else { 0 };
            out.push(b);
        }
        out
    }
}

//! What a page says, as it is written: bytes and not text, because checking that each number is
//! valid text took longer than making it.
use std::fmt;

/// The drawing operators of a page, or a part of them.
#[derive(Default)]
pub struct Content(pub Vec<u8>);

const PAIRS: [[u8; 2]; 100] = {
    let mut t = [[0; 2]; 100];
    let mut i = 0;
    while i < 100 {
        t[i] = [b'0' + (i / 10) as u8, b'0' + (i % 10) as u8];
        i += 1;
    }
    t
};

impl Content {
    #[inline]
    pub fn push(&mut self, c: u8) {
        self.0.push(c);
    }
    #[inline]
    pub fn push_str(&mut self, s: &str) {
        self.0.extend_from_slice(s.as_bytes());
    }
    /// A few bytes known beforehand: without a call to copy them.
    #[inline]
    pub fn put<const N: usize>(&mut self, b: &[u8; N]) {
        self.0.extend_from_slice(b);
    }
    /// A whole number.
    #[inline(never)]
    pub fn whole(&mut self, v: usize) {
        if v < 10 {
            return self.push(b'0' + v as u8);
        }
        let _ = fmt::Write::write_fmt(self, format_args!("{v}"));
    }
    /// The number with two decimals at most and no extra zeros: it is what repeats most when exporting.
    #[inline(never)]
    pub fn digit(&mut self, x: f32) {
        if !x.is_finite() {
            return self.push(b'0');
        }
        // An f32 times 100 fits exactly in an f64, and adding this leaves no room for decimals: it
        // rounds the same as `{:.2}`, ties to even.
        const NO_DECIMALS: f64 = 6_755_399_441_055_744.;
        let c = (x.clamp(-1e6, 1e6) as f64 * 100. + NO_DECIMALS - NO_DECIMALS) as i32;
        if c < 0 {
            self.push(b'-');
        }
        let (whole, part) = (c.unsigned_abs() / 100, c.unsigned_abs() % 100);
        // From one to seven figures.
        if whole < 10 {
            self.push(b'0' + whole as u8);
        } else if whole < 100 {
            self.put(&PAIRS[whole as usize]);
        } else if whole < 1000 {
            self.push(b'0' + (whole / 100) as u8);
            self.put(&PAIRS[(whole % 100) as usize]);
        } else {
            let mut b = [0; 7];
            let (mut i, mut v) = (b.len(), whole);
            while v > 0 {
                i -= 1;
                b[i] = b'0' + (v % 10) as u8;
                v /= 10;
            }
            self.0.extend_from_slice(&b[i..]);
        }
        if part != 0 {
            let [a, b] = PAIRS[part as usize];
            if b == b'0' {
                self.put(&[b'.', a]);
            } else {
                self.put(&[b'.', a, b]);
            }
        }
    }
    /// Several numbers, each followed by a space.
    #[inline(never)]
    pub fn digits(&mut self, v: &[f32]) {
        for x in v {
            self.digit(*x);
            self.push(b' ');
        }
    }
}
impl fmt::Write for Content {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.push_str(s);
        Ok(())
    }
}
impl std::ops::AddAssign<&str> for Content {
    fn add_assign(&mut self, s: &str) {
        self.push_str(s);
    }
}

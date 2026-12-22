//! A fast hash for short keys (FxHash's), for the caches that are asked for each word or letter that
//! is drawn: the standard one would cost more than everything else.
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Default, Clone, Copy)]
pub struct FastHasher(u64);
pub type FastBuildHasher = BuildHasherDefault<FastHasher>;
pub type FastMap<K, V> = std::collections::HashMap<K, V, FastBuildHasher>;

impl Hasher for FastHasher {
    #[inline]
    fn finish(&self) -> u64 {
        // The best bits are the highest, and the table begins with the lowest.
        self.0.rotate_left(26)
    }
    #[inline]
    fn write(&mut self, b: &[u8]) {
        let (all, rest) = b.as_chunks::<8>();
        for x in all {
            self.write_u64(u64::from_le_bytes(*x));
        }
        if !rest.is_empty() {
            let mut last = [0; 8];
            for (d, x) in last.iter_mut().zip(rest) {
                *d = *x;
            }
            self.write_u64(u64::from_le_bytes(last) ^ (rest.len() as u64) << 56);
        }
    }
    #[inline]
    fn write_u64(&mut self, x: u64) {
        self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
    #[inline]
    fn write_u8(&mut self, x: u8) {
        self.write_u64(x as u64)
    }
    #[inline]
    fn write_u16(&mut self, x: u16) {
        self.write_u64(x as u64)
    }
    #[inline]
    fn write_u32(&mut self, x: u32) {
        self.write_u64(x as u64)
    }
    #[inline]
    fn write_usize(&mut self, x: usize) {
        self.write_u64(x as u64)
    }
}

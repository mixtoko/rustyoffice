//! A fast hash for short keys (FxHash's), for the caches that are asked for each word or letter that
//! is drawn: the standard one would cost more than everything else.
use std::hash::{BuildHasher, Hasher, RandomState};
use std::sync::OnceLock;

#[derive(Default, Clone, Copy)]
pub struct FastHasher(u64);
/// Begins each time the program starts from another number: with one known beforehand, a document
/// could bring thousands of words made to go to the same place, and finding each one takes as long
/// as going over all of them.
#[derive(Clone, Copy)]
pub struct FastBuildHasher(u64);
impl Default for FastBuildHasher {
    #[inline]
    fn default() -> Self {
        static SEED: OnceLock<u64> = OnceLock::new();
        FastBuildHasher(*SEED.get_or_init(|| RandomState::new().build_hasher().finish()))
    }
}
impl BuildHasher for FastBuildHasher {
    type Hasher = FastHasher;
    #[inline]
    fn build_hasher(&self) -> FastHasher {
        FastHasher(self.0)
    }
}
pub type FastMap<K, V> = std::collections::HashMap<K, V, FastBuildHasher>;

/// From one to seven bytes as a number, the first one the lowest. Most words are no longer than that:
/// they are read in two goes, not one by one.
#[inline]
fn few(b: &[u8]) -> u64 {
    let n = b.len();
    if let (Some(first), Some(last)) = (b.first_chunk::<4>(), b.last_chunk::<4>()) {
        // Of the last four, those that are not among the first.
        let more = u32::from_le_bytes(*last) as u64 >> (8 * (8 - n));
        u32::from_le_bytes(*first) as u64 | more << 32
    } else {
        let at = |i: usize| (b[i] as u64) << (8 * i);
        at(0) | at(n / 2) | at(n - 1)
    }
}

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
            self.write_u64(few(rest) ^ (rest.len() as u64) << 56);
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::Hash;

    #[test]
    fn a_few_bytes_are_read_as_they_are() {
        for n in 1..8 {
            let b: Vec<u8> = (0..n).map(|i| 0x81 + 13 * i as u8).collect();
            let mut all = [0; 8];
            all[..n].copy_from_slice(&b);
            assert_eq!(few(&b), u64::from_le_bytes(all), "{n}");
        }
    }

    /// Words made so that all have the same number with nothing else in it.
    fn made_alike(n: usize) -> Vec<String> {
        let key = |w: &str| {
            let mut h = FastHasher::default();
            w.hash(&mut h);
            h.finish()
        };
        let k = 0x51_7c_c1_b7_27_22_0a_95u64;
        let state = |b: &[u8]| u64::from_le_bytes(b.try_into().unwrap()).wrapping_mul(k).rotate_left(5);
        let first = state(b"palabra0") ^ u64::from_le_bytes(*b"palabra0");
        let mut o = vec![];
        for i in 0u64.. {
            let a = format!("{:08}", i % 100_000_000);
            let b = (state(a.as_bytes()) ^ first).to_le_bytes();
            if b.iter().all(|c| (32..127).contains(c)) {
                o.push(a + std::str::from_utf8(&b).unwrap());
                if o.len() == n {
                    break;
                }
            }
        }
        assert!(o.iter().all(|w| key(w) == key(&o[0])));
        o
    }
    #[test]
    fn words_made_alike_are_told_apart() {
        let v = made_alike(20_000);
        let t = testdir::CpuTimer::start();
        let mut m: FastMap<Box<str>, usize> = FastMap::default();
        m.extend(v.iter().enumerate().map(|(i, w)| (w.as_str().into(), i)));
        assert!(v.iter().enumerate().all(|(i, w)| m[w.as_str()] == i));
        assert!(t.elapsed().as_secs_f64() < 0.5, "{:?}", t.elapsed());
    }
}

//! What several packages may read together, such as the documents inside of another one: a few kilobytes
//! can name the same part many times, and that part be very big once open.
use crate::Package;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;

/// An element of XML, and each of its attributes.
const ELEMENT: u64 = 4;

/// Once something does not fit there is nothing left for anybody.
pub struct Allowance {
    bytes: AtomicU64,
    marks: AtomicU64,
}
impl Allowance {
    /// So many bytes, once decompressed, with so many elements (an attribute counts as a quarter of one).
    pub fn new(bytes: u64, elements: u64) -> Allowance {
        Allowance { bytes: AtomicU64::new(bytes), marks: AtomicU64::new(elements.saturating_mul(ELEMENT)) }
    }
    pub fn is_spent(&self) -> bool {
        self.bytes.load(Relaxed) == 0
    }
    /// Whether so much is still left.
    pub fn fits(&self, bytes: u64, elements: u64) -> bool {
        !self.is_spent() && self.bytes.load(Relaxed) >= bytes && self.marks.load(Relaxed) / ELEMENT >= elements
    }
    pub fn take(&self, bytes: u64, elements: u64) -> bool {
        self.take_marks(bytes, elements.saturating_mul(ELEMENT))
    }
    /// What a text with marks takes.
    pub fn take_text(&self, b: &[u8]) -> bool {
        self.take_marks(b.len() as u64, marks(b, &mut 0))
    }
    pub(crate) fn take_marks(&self, bytes: u64, marks: u64) -> bool {
        match (self.bytes.load(Relaxed).checked_sub(bytes), self.marks.load(Relaxed).checked_sub(marks)) {
            (Some(b), Some(m)) if !self.is_spent() => {
                self.bytes.store(b, Relaxed);
                self.marks.store(m, Relaxed);
                true
            }
            _ => {
                self.bytes.store(0, Relaxed);
                false
            }
        }
    }
}

/// The elements and attributes that begin in a piece of XML, in quarters of an element. `last`: the byte
/// before it. With two bytes for each letter, one of the two next to a sign is a zero.
pub(crate) fn marks(b: &[u8], last: &mut u8) -> u64 {
    let mut n = 0;
    for &c in b {
        match *last {
            b'<' if c.is_ascii_alphabetic() || matches!(c, b'_' | b':' | 0 | 0xC0..) => n += ELEMENT,
            b'=' if matches!(c, b'"' | b'\'' | b' ' | b'\t' | b'\r' | b'\n' | 0) => n += 1,
            _ => {}
        }
        *last = c;
    }
    n
}

impl Package {
    /// All that is read from now on is also taken from this.
    pub fn share(&mut self, a: Arc<Allowance>) {
        self.allowance = Some(a);
    }
    pub fn allowance(&self) -> Option<Arc<Allowance>> {
        self.allowance.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_text_takes() {
        let n = |s: &str| marks(s.as_bytes(), &mut 0);
        assert_eq!(n("<?xml version=\"1.0\"?><a b=\"1\" c = '2'><!-- x --><d/>1 < 2 = 3</a>"), 1 + 4 + 1 + 1 + 4 + 1);
        // Cut anywhere.
        let mut last = 0;
        assert_eq!(b"<a b=\"\"/>".iter().map(|c| marks(&[*c], &mut last)).sum::<u64>(), 5);
        let wide = |f: fn(u16) -> [u8; 2]| "<a b=\"\"/>".encode_utf16().flat_map(f).collect::<Vec<_>>();
        assert_eq!(marks(&wide(u16::to_le_bytes), &mut 0), 5);
        assert!(marks(&wide(u16::to_be_bytes), &mut 0) >= 5);
    }
    #[test]
    fn it_is_of_all_of_them() {
        let part = format!("<a>{}</a>", "<b/>".repeat(100));
        let file = Package::new(&[("a.xml", &part)]).write().unwrap();
        let a = Arc::new(Allowance::new(10_000, 350));
        let read = || {
            let mut q = Package::from_bytes(file.clone()).unwrap();
            q.share(a.clone());
            q.xml("a.xml").is_ok()
        };
        assert_eq!([read(), read(), read(), read(), read()], [true, true, true, false, false]);
        assert!(a.is_spent() && !a.fits(0, 0) && !a.take(0, 0));
    }
}

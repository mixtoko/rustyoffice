//! Parts that many others name, such as the logo of every sheet: each one is read and kept once
//! for the whole file, so that a file of a few KB does not take gigabytes.
use crate::Package;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug)]
pub struct SharedParts {
    known: HashMap<String, Option<Arc<Vec<u8>>>>,
    left: usize,
    /// Some was left out because of its size: it is still in the package.
    pub full: bool,
}
impl SharedParts {
    /// With that many bytes for all of them.
    pub fn new(max: usize) -> SharedParts {
        SharedParts { known: HashMap::new(), left: max, full: false }
    }
    pub fn get(&mut self, q: &mut Package, part: &str) -> Option<Arc<Vec<u8>>> {
        let k = crate::normal(part);
        if let Some(x) = self.known.get(&k) {
            return x.clone();
        }
        let b = if self.left == 0 { Err(crate::Error::Large) } else { q.shared(part) };
        self.full |= matches!(b, Err(crate::Error::Large));
        let mut b = b.ok();
        if b.as_ref().is_some_and(|b| b.len() > self.left) {
            (b, self.full) = (None, true);
        }
        self.left -= b.as_ref().map_or(0, |b| b.len());
        self.known.insert(k, b.clone());
        b
    }
}

#[test]
fn once_and_only_so_many() {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (n, size) in [("a.png", 60), ("b.png", 60), ("c.png", 40)] {
        z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut z, &vec![7; size]).unwrap();
    }
    let mut q = Package::from_bytes(z.finish().unwrap().into_inner()).unwrap();
    let mut p = SharedParts::new(100);
    let a = p.get(&mut q, "a.png").unwrap();
    assert!(Arc::ptr_eq(&a, &p.get(&mut q, "/A.png").unwrap()));
    assert!(p.get(&mut q, "no.png").is_none() && !p.full);
    assert!(p.get(&mut q, "b.png").is_none() && p.full);
    assert_eq!(p.get(&mut q, "c.png").map(|b| b.len()), Some(40));
}

/// What was put in the package is not kept twice.
#[test]
fn the_same_bytes_as_the_package() {
    let mut q = Package::new(&[]);
    q.set("a.png", vec![7; 60]);
    let a = SharedParts::new(100).get(&mut q, "a.png").unwrap();
    assert!(Arc::ptr_eq(&a, &q.shared("a.png").unwrap()));
}

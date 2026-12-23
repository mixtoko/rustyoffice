//! Documents made with our own editors, one per thing that can be inserted or applied in each
//! program and one with everything, to check that what is saved opens in other programs.
//! The tests are in `tests/`.
pub mod calc;
pub mod slides;
pub mod strict;
pub mod writer;

/// A document as OOXML, and what must still be in it wherever it is saved.
pub struct Sample {
    pub name: &'static str,
    pub ooxml: Vec<u8>,
    /// What LibreOffice must have after opening it: a piece of its flat ODF, and how many at least.
    pub expect: Vec<(&'static str, usize)>,
    /// Words that must be there.
    pub words: Vec<&'static str>,
}

/// A 1 × 1 PNG.
pub const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, b'I', b'D', b'A', b'T', 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0, 5, 0, 1, 0xFF, 0x56, 0xC7, 0x2F, 0x0D, 0,
    0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
];
pub const SVG: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"20\"><rect width=\"40\" height=\"20\" fill=\"#c00\"/></svg>";

/// A second of silence, more or less.
pub fn wav() -> Vec<u8> {
    let mut b = b"RIFF\x2c\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x08\0\0\0".to_vec();
    b.extend([128; 8]);
    b
}

type What = (&'static str, &'static [(&'static str, usize)], &'static [&'static str]);

/// The samples of a list of features: `make` does the document of one of them, or of all.
fn gather(v: Vec<What>, make: &dyn Fn(Option<usize>) -> Result<Vec<u8>, String>) -> Vec<Sample> {
    let bad: Vec<String> = (0..v.len()).filter_map(|k| make(Some(k)).err()).collect();
    assert!(bad.is_empty(), "samples that cannot be made:\n{}", bad.join("\n"));
    let done = |k| make(k).unwrap_or_else(|e| panic!("everything: {e}"));
    let mut o: Vec<Sample> = v.iter().enumerate().map(|(k, f)| Sample { name: f.0, ooxml: done(Some(k)), expect: f.1.to_vec(), words: f.2.to_vec() }).collect();
    // The needles of several features are asked for as many times as the one that needs most.
    let mut expect: Vec<(&str, usize)> = vec![];
    for (n, k) in v.iter().flat_map(|f| f.1) {
        match expect.iter_mut().find(|x| x.0 == *n) {
            Some(x) => x.1 = x.1.max(*k),
            None => expect.push((n, *k)),
        }
    }
    o.push(Sample { name: "everything", ooxml: done(None), expect, words: v.iter().flat_map(|f| f.2).copied().collect() });
    o
}

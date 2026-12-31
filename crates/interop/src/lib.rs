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

/// A PNG of 16 × 16 with a colour in each quarter, to see if it is turned, cut or changed.
#[rustfmt::skip]
pub const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00, 0x10, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x91, 0x68, 0x36, 0x00, 0x00, 0x00, 0x26, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x38, 0x21, 0x27, 0x87, 0x15, 0x7d, 0x38, 0xa1, 0x81, 0x15, 0x31, 0x8c, 0x6a, 0xa0, 0x89, 0x06, 0xb9, 0x1e, 0x1b, 0xac, 0x48, 0xc3, 0x6d, 0x1f, 0x56, 0x34, 0xaa, 0x81, 0x26, 0x1a, 0x00, 0x49, 0x35, 0x3d, 0x90, 0x1a, 0x2a, 0x91, 0x8d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];
pub const SVG: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"20\"><rect width=\"20\" height=\"10\" fill=\"#c81e1e\"/><rect x=\"20\" width=\"20\" height=\"10\" fill=\"#f0c828\"/><rect y=\"10\" width=\"20\" height=\"10\" fill=\"#1e8c3c\"/><rect x=\"20\" y=\"10\" width=\"20\" height=\"10\" fill=\"#2846be\"/></svg>";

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
    let far = o.iter().find(|s| matches!(s.name, "picture" | "pictures")).map(|s| linked(&s.ooxml));
    o.extend(far.map(|ooxml| Sample { name: "linked-picture", ooxml, expect: vec![("/nowhere/cat.png", 1)], words: vec![] }));
    o.push(Sample { name: "everything", ooxml: done(None), expect, words: v.iter().flat_map(|f| f.2).copied().collect() });
    o
}

/// Where the picture of the sample `linked-picture` is: nowhere.
const ADDRESS: &str = "file:///nowhere/cat.png";
/// The same document with its first picture out of it.
fn linked(ooxml: &[u8]) -> Vec<u8> {
    let mut q = ooxml::Package::from_bytes(ooxml.to_vec()).unwrap();
    let part = ["word/document.xml", "xl/drawings/drawing1.xml", "ppt/slides/slide1.xml"].into_iter().find(|n| q.exists(n)).expect("a part with pictures");
    let id = ooxml::parts::add_relationship(&mut q, part, "", "image").unwrap();
    let rels = ooxml::parts::rels_path(part);
    let r = String::from_utf8(q.part(&rels).unwrap()).unwrap();
    let at = r.find(&format!("Id=\"{id}\"")).unwrap();
    q.set(&rels, format!("{}{}", &r[..at], r[at..].replacen("Target=\"/\"", &format!("Target=\"{ADDRESS}\" TargetMode=\"External\""), 1)).into_bytes());
    let x = String::from_utf8(q.part(part).unwrap()).unwrap();
    let from = x.find(" r:embed=\"").unwrap();
    let to = from + 10 + x[from + 10..].find('"').unwrap() + 1;
    q.set(part, format!("{} r:link=\"{id}\"{}", &x[..from], &x[to..]).into_bytes());
    q.write().unwrap()
}

/// What the diagrams say.
const LIST: &str = "Dirección\n    Compras\n    Ventas & más\nTaller\nCalidad";
/// The width of a text at size 1, that of a wide letter: no fonts are needed to make the samples.
pub fn width(s: &str, _bold: bool) -> f32 {
    s.chars().count() as f32 * 0.6
}

/// Does something with each unusual text in each place, that says whether it was taken and what was not right. Unless
/// `every` one is wanted, a third of them in each place, other ones in the next, and all of them in the first places.
pub fn each_odd_text(every: bool, places: impl Iterator<Item = &'static str>, act: &(dyn Fn(usize, &str) -> (bool, Result<(), String>) + Sync)) {
    let (places, texts): (Vec<&str>, _) = (places.collect(), testdir::odd::texts());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let found = std::sync::Mutex::new(vec![]);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(place) = places.get(k) else { return };
                let mut taken = false;
                for (_, t) in texts.iter().enumerate().filter(|(j, t)| every || k < 3 || t.len() < 10_000 && (j + k) % 3 == 0) {
                    let short: String = t.chars().take(20).collect();
                    let bad = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| act(k, t))) {
                        Ok((ok, r)) => {
                            taken |= ok;
                            r.err()
                        }
                        Err(_) => Some("it closes".into()),
                    };
                    found.lock().unwrap().extend(bad.map(|m| format!("{place} {short:?}: {m}")));
                }
                if !taken {
                    found.lock().unwrap().push(format!("{place} takes nothing"));
                }
            });
        }
    });
    let found = found.into_inner().unwrap();
    assert!(found.is_empty(), "{} not right:\n{}", found.len(), found.join("\n"));
}

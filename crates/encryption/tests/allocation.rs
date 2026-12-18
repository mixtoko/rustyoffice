//! Found while fuzzing the encryption target: sizes a file declares (a ZIP entry's
//! uncompressed size, the `manifest:size` of an entry) were allocated ahead, so a one-kilobyte
//! file made the reader take hundreds of megabytes. This test binary counts the heap to check
//! they no longer are.
use encryption::odf;
use std::alloc::{GlobalAlloc, Layout, System};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
// SAFETY: every call goes to `System`; the counters are only read by the test.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = System.alloc(l);
        if !p.is_null() {
            PEAK.fetch_max(LIVE.fetch_add(l.size(), Relaxed) + l.size(), Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l);
        LIVE.fetch_sub(l.size(), Relaxed);
    }
}
#[global_allocator]
static A: Counting = Counting;

/// Heap taken by `f` beyond what was in use before it.
fn peak_of(f: impl FnOnce()) -> usize {
    let base = LIVE.load(Relaxed);
    PEAK.store(base, Relaxed);
    f();
    PEAK.load(Relaxed) - base
}

/// Sets the uncompressed size of entry `name` in the local header and the central directory.
fn lie_about_size(zip: &mut [u8], name: &str, size: u32) {
    let n = name.as_bytes();
    for i in 0..zip.len().saturating_sub(46) {
        if zip[i..].starts_with(b"PK\x03\x04") && zip[i + 30..].starts_with(n) && zip[i + 26..i + 28] == (n.len() as u16).to_le_bytes() {
            zip[i + 22..i + 26].copy_from_slice(&size.to_le_bytes());
        }
        if zip[i..].starts_with(b"PK\x01\x02") && zip[i + 46..].starts_with(n) && zip[i + 28..i + 30] == (n.len() as u16).to_le_bytes() {
            zip[i + 24..i + 28].copy_from_slice(&size.to_le_bytes());
        }
    }
}

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (n, b) in entries {
        w.start_file(*n, o).unwrap();
        w.write_all(b).unwrap();
    }
    w.finish().unwrap().into_inner()
}

const LIMIT: usize = 32 << 20;

#[test]
fn declared_zip_entry_size_is_not_allocated() {
    let manifest = r#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="encrypted-package" manifest:size="10"><manifest:encryption-data><manifest:algorithm manifest:algorithm-name="http://www.w3.org/2009/xmlenc11#aes256-gcm" manifest:initialisation-vector="AAAAAAAAAAAAAAAA"/><manifest:key-derivation manifest:key-derivation-name="PBKDF2" manifest:iteration-count="1" manifest:salt="AAAAAAAAAAAAAAAAAAAAAA==" manifest:key-size="32"/></manifest:encryption-data></manifest:file-entry></manifest:manifest>"#;
    let mut f = zip(&[("mimetype", b"application/vnd.oasis.opendocument.text"), ("encrypted-package", &[7u8; 64]), ("META-INF/manifest.xml", manifest.as_bytes())]);
    lie_about_size(&mut f, "encrypted-package", 500 << 20);
    let used = peak_of(|| assert!(odf::decrypt(&f, "x").is_err()));
    assert!(used < LIMIT, "{} MB for a {}-byte file", used >> 20, f.len());
}

#[test]
fn declared_manifest_size_is_not_allocated() {
    let odt = zip(&[
        ("mimetype", b"application/vnd.oasis.opendocument.text"),
        ("content.xml", b"<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\"/>"),
        ("META-INF/manifest.xml", b"<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/></manifest:manifest>"),
    ]);
    let enc = odf::encrypt_with_cost(&odt, "x", odf::Scheme::PerEntry, 1, (1, 8, 1)).unwrap();
    // The manifest is in the clear: anyone can change the size it gives for an entry.
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&enc[..])).unwrap();
    let mut entries = vec![];
    for i in 0..z.len() {
        let mut e = z.by_index(i).unwrap();
        let name = e.name().unwrap().to_string();
        let mut v = vec![];
        std::io::Read::read_to_end(&mut e, &mut v).unwrap();
        if name == "META-INF/manifest.xml" {
            let s = String::from_utf8(v).unwrap();
            let k = s.find("manifest:size=\"").unwrap() + 15;
            let end = k + s[k..].find('"').unwrap();
            v = format!("{}{}{}", &s[..k], 400 << 20, &s[end..]).into_bytes();
        }
        entries.push((name, v));
    }
    let refs: Vec<(&str, &[u8])> = entries.iter().map(|(n, v)| (n.as_str(), &v[..])).collect();
    let f = zip(&refs);
    let used = peak_of(|| {
        let _ = odf::decrypt(&f, "x");
    });
    assert!(used < LIMIT, "{} MB for a {}-byte file", used >> 20, f.len());
}

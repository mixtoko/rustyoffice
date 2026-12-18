//! Found while fuzzing the slides target: the uncompressed size a ZIP entry declares was
//! allocated ahead (up to 64 MB per part), so a small ODP made the reader take that much and
//! keep it with the part. This test binary counts the heap to check it no longer does.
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

#[test]
fn declared_part_size_is_not_allocated() {
    let ns = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0""#;
    let content = format!(r#"<office:document-content {ns}><office:body><office:presentation><draw:page><draw:rect svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="2cm"/></draw:page></office:presentation></office:body></office:document-content>"#);
    let styles = format!("<office:document-styles {ns}/>");
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (n, b) in [("mimetype", "application/vnd.oasis.opendocument.presentation"), ("content.xml", &content), ("styles.xml", &styles)] {
        w.start_file(n, o).unwrap();
        w.write_all(b.as_bytes()).unwrap();
    }
    let mut f = w.finish().unwrap().into_inner();
    // Every part says it is 60 MB, in its local header and in the central directory.
    for i in 0..f.len() - 30 {
        if f[i..].starts_with(b"PK\x03\x04") {
            f[i + 22..i + 26].copy_from_slice(&(60u32 << 20).to_le_bytes());
        }
        if f[i..].starts_with(b"PK\x01\x02") {
            f[i + 24..i + 28].copy_from_slice(&(60u32 << 20).to_le_bytes());
        }
    }
    let base = LIVE.load(Relaxed);
    PEAK.store(base, Relaxed);
    let _ = odf::slides::to_pptx(&f);
    let used = PEAK.load(Relaxed) - base;
    assert!(used < 32 << 20, "{} MB for a {}-byte file", used >> 20, f.len());
}

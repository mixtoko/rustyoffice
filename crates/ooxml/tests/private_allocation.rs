//! A small file must not take gigabytes when the personal data is taken out: this test binary counts the heap.
use ooxml::private::People;
use ooxml::Package;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;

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
fn a_part_takes_no_more_than_itself() {
    const SIZE: usize = 24 << 20;
    let w = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
    let bits = |s: &str| s.repeat(SIZE / s.len());
    for (what, x) in [
        ("attributes of a root", format!("<r{}/>", bits(" a=\"\"")).into_bytes()),
        ("attributes further on", format!("<w:document {w}><w:p author=\"\"{}/></w:document>", bits(" a=\"\"")).into_bytes()),
        ("elements inside others", format!("<w:document {w} author=\"\">{}", bits("<a>")).into_bytes()),
        ("not letters", vec![0xFF; SIZE]),
        ("not letters in a known one", [format!("<w:document {w}>author").into_bytes(), vec![0xFF; SIZE]].concat()),
    ] {
        let mut q = Package::new(&[]);
        q.set("word/document.xml", x);
        let b = Arc::new(q.write().unwrap());
        drop(q);
        let base = LIVE.load(Relaxed);
        PEAK.store(base, Relaxed);
        assert!(People::new(true).remove(&b).is_none());
        let took = PEAK.load(Relaxed) - base;
        // While it is read, what holds it grows by doubling.
        assert!(took < 4 * SIZE, "{what}: {} MB", took >> 20);
    }
}

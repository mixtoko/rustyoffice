//! Files of a few kilobytes that asked for gigabytes or minutes: each one is opened as the
//! editor does (as a drawing, then as slides with their fonts) within a time and a heap. All in
//! one test: this binary counts its heap, and tests of the same one run at once.
use pdf_import::hostile::*;
use std::alloc::{GlobalAlloc, Layout, System};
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

/// As it is opened; gives the warnings of the import.
fn open(b: Vec<u8>, fonts: &mut render::Fonts) -> Vec<String> {
    let (odg, warnings) = if b.starts_with(b"%PDF") {
        let c = pdf_import::to_odg(b, None, &Default::default()).unwrap();
        (c.odg, c.warnings)
    } else {
        (b, vec![])
    };
    let pptx = odf::slides::to_pptx(&odg).unwrap().bytes;
    drop(odg);
    let mut q = ooxml::Package::from_bytes(pptx).unwrap();
    presentation::read(&mut q, fonts, &mut |_| {}).unwrap();
    warnings
}

#[test]
fn small_files_ask_for_little() {
    let boxes = "0 0 612 792 re f\n";
    let line = "0 300 m 612 310 l S\n";
    let mut cases = vec![
        ("table of codes", jbig2_table(33 << 20), false),
        ("a table of codes that is not seen", jbig2_hidden_table(24 << 20), false),
        ("dictionaries that keep their state", jbig2_dictionaries(20_000), false),
        ("noise in a JPEG 2000 picture", jpx_noise(3200, 200_000, 1), false),
        ("noise in many JPEG 2000 pictures", jpx_noise(1600, 100_000, 12), false),
        ("last codes", last_codes(4096), false),
        ("boxes through a clip", through_a_zigzag(1400, 59_000, boxes), true),
        ("smaller boxes through a clip", through_a_zigzag(1400, 59_000, "1 1 610 790 re f\n"), true),
        ("gradients through a clip", through_a_zigzag(1400, 20_000, "/S sh\n"), true),
        ("lines through a clip", through_a_zigzag(1400, 2000, line), false),
        ("a clip too large to cut", through_a_zigzag(6000, 200, &format!("10 10 500 700 re f {line}")), true),
        ("characters that are not there", missing_cids(2000), false),
        ("many small cuts", small_cuts(1000), true),
        ("annotations that lead to themselves", tangled_annotations(120, 300), true),
        ("fields with long lists and texts", heavy_fields(20_000, 5000, 190_000), false),
        ("empty cells", empty_tiles(100_000), false),
        ("many pages", many_pages(2000, 300_000), true),
        ("letters that are drawn", drawn_font(&b"0 0 9 9 re f ".repeat(1000), &b"BT /F 9 Tf 50 700 Td (bbbbbbbbbbbbbbbb) Tj ET ".repeat(5000)), true),
        ("packed twice", packed_twice(250), true),
        ("the same content again and again", same_content(600, 512), true),
    ];
    cases.extend(jpx_large().into_iter().map(|(n, b)| (n, b, true)));
    cases.extend(slow_annotations(8 << 20, 10, 10_000).into_iter().map(|(n, b)| (n, b, false)));
    cases.extend(drawings(1).into_iter().map(|(n, b)| (n, b, false)));
    // The installed fonts are not of the file.
    let mut fonts = render::Fonts::default();
    open(through_a_zigzag(3, 1, "BT ET"), &mut fonts);
    // Without optimizing, all of this is many times slower.
    let most = if cfg!(debug_assertions) { 40. } else { 2. };
    let mut bad = vec![];
    for (name, b, warned) in cases {
        let size = b.len();
        let base = LIVE.load(Relaxed);
        PEAK.store(base, Relaxed);
        let t = testdir::CpuTimer::start();
        // Its form is read apart, when somebody fills it in.
        let form = b.starts_with(b"%PDF").then(|| pdf_import::forms::read(&b, None).unwrap());
        let w = open(b, &mut fonts);
        let (t, mb) = (t.elapsed().as_secs_f64(), (PEAK.load(Relaxed) - base) >> 20);
        println!("{name}: {size} bytes, {t:.2} s, {mb} MB, {w:?}, {} fields", form.map_or(0, |f| f.fields.len()));
        // As many shapes as are taken from a file.
        let room = match name {
            "many pages" => 450,
            "packed twice" | "the same content again and again" => 80,
            _ => 300,
        };
        if t > most || mb > room || (warned && w.is_empty()) {
            bad.push(format!("{name}: {t:.2} s, {mb} MB, {w:?}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

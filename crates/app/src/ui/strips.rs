//! Pages as strips of pixels, for printers that take pictures and not PDF (GDI on Windows).
//! A page at the resolution of the printer does not fit in memory comfortably (an A4 at
//! 600 dpi is 139 MB), so it is painted and handed over a strip at a time, and what is white is
//! not sent. There is nothing of any system here.
#![cfg_attr(not(any(windows, test)), allow(dead_code))]
use layout::Page;
use render::{Canvas, Painter};

/// More than this is not seen on paper and takes four times as long.
const MAX_DPI: f32 = 600.;
/// Pixels of a strip, at most.
const STRIP: usize = 4 << 20;

/// The paper as the printer gives it, in its dots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paper {
    pub dpi: (f32, f32),
    /// The whole sheet.
    pub size: (i32, i32),
    /// Where the part that can be printed starts, which is where the drawing starts counting.
    pub origin: (i32, i32),
}
/// Takes 24-bit pixels (blue, green, red; rows padded to four bytes) for a place of the sheet:
/// left, top, width and height, in dots of the printer.
pub trait Sink {
    fn strip(&mut self, px: &[u8], w: usize, h: usize, at: [i32; 4]) -> Result<(), String>;
}

/// Whether something of a rectangle (`at`) falls inside the part that can be printed, which
/// starts at the origin.
pub fn visible(at: [i32; 4], area: (i32, i32)) -> bool {
    let [x, y, w, h] = at.map(i64::from);
    w > 0 && h > 0 && x < area.0.into() && y < area.1.into() && x + w > 0 && y + h > 0
}

/// Where a page goes: pixels painted per point, and printer dots per painted pixel with the
/// place of the first.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    k: f32,
    step: (f32, f32),
    at: (f32, f32),
}
fn place(page: (f32, f32), p: &Paper) -> Place {
    let low = p.dpi.0.min(p.dpi.1);
    let ours = low.min(MAX_DPI);
    // The sheet is the one asked for, or the closest the printer has: then the page is made to
    // fit, and only then, as a scale of 99.7 % would blur every line.
    let whole = (page.0 / 72. * p.dpi.0, page.1 / 72. * p.dpi.1);
    let fit = (p.size.0 as f32 / whole.0.max(1.)).min(p.size.1 as f32 / whole.1.max(1.));
    let fit = if fit < 0.98 { fit } else { 1. };
    let step = (p.dpi.0 / ours, p.dpi.1 / ours);
    let at = ((p.size.0 as f32 - whole.0 * fit) / 2. - p.origin.0 as f32, (p.size.1 as f32 - whole.1 * fit) / 2. - p.origin.1 as f32);
    // Less than a millimetre of difference is rounding: the page starts at the corner.
    let tidy = |v: f32, origin: i32, dpi: f32| if (v + origin as f32).abs() < dpi / 25.4 { -origin as f32 } else { v.round() };
    Place { k: ours / 72. * fit, step, at: (tidy(at.0, p.origin.0, p.dpi.0), tidy(at.1, p.origin.1, p.dpi.1)) }
}

/// Paints a page on the sheet. `stop` is asked between strips.
pub fn page(p: &Page, paper: &Paper, grey: bool, painter: &mut Painter, out: &mut dyn Sink, stop: &dyn Fn() -> bool) -> Result<(), String> {
    let c = place((p.width, p.height), paper);
    let (w, h) = (((p.width * c.k).round() as usize).clamp(1, 40_000), ((p.height * c.k).round() as usize).clamp(1, 60_000));
    let rows = (STRIP / w).clamp(1, h);
    let mut px = vec![0u32; w * rows];
    let stride = (w * 3 + 3) & !3;
    let mut bytes = vec![];
    let mut y = 0;
    while y < h {
        if stop() {
            return Err("cancelado".into());
        }
        let n = rows.min(h - y);
        let px = &mut px[..w * n];
        px.fill(0xFFFFFF);
        painter.paint(&mut Canvas::new(px, w, n), &p.commands, c.k, 0., -(y as f32));
        let white = |r: &[u32]| r.iter().all(|c| c & 0xFFFFFF == 0xFFFFFF);
        let first = px.chunks_exact(w).position(|r| !white(r));
        let last = px.chunks_exact(w).rposition(|r| !white(r));
        if let (Some(a), Some(b)) = (first, last) {
            bytes.clear();
            bytes.reserve(stride * (b - a + 1));
            for r in px[a * w..(b + 1) * w].chunks_exact(w) {
                for c in r {
                    let [b, g, r, _] = c.to_le_bytes();
                    if grey {
                        let v = ((r as u32 * 299 + g as u32 * 587 + b as u32 * 114) / 1000) as u8;
                        bytes.extend([v; 3]);
                    } else {
                        bytes.extend([b, g, r]);
                    }
                }
                bytes.resize(bytes.len().next_multiple_of(4), 0);
            }
            // Rounding the edges, and not the heights, leaves no gap between strips.
            let edge = |v: usize| (c.at.1 + v as f32 * c.step.1).round() as i32;
            let (top, bottom) = (edge(y + a), edge(y + b + 1));
            out.strip(&bytes, w, b - a + 1, [c.at.0 as i32, top, (w as f32 * c.step.0).round() as i32, bottom - top])?;
        }
        y += n;
    }
    Ok(())
}

/// How the copies come out: how many the printer makes by itself, and the sides to send, in
/// order (`None` is a blank one).
pub fn copies(sides: usize, copies: u32, collated: bool, duplex: bool, own: bool) -> (u32, Vec<Option<usize>>) {
    let copies = copies.clamp(1, 999);
    if own || copies == 1 {
        return (copies, (0..sides).map(Some).collect());
    }
    // Each copy starts on a sheet of its own.
    let mut one: Vec<Option<usize>> = (0..sides).map(Some).collect();
    if duplex && sides % 2 == 1 {
        one.push(None);
    }
    let v = if collated {
        (0..copies).flat_map(|_| one.iter().copied()).collect()
    } else {
        one.chunks(if duplex { 2 } else { 1 }).flat_map(|s| (0..copies).flat_map(move |_| s.iter().copied())).collect()
    };
    (1, v)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use render::Command;

    /// Puts the strips together again, with the nearest pixel.
    pub struct Sheet {
        pub w: i32,
        pub h: i32,
        pub px: Vec<u32>,
        pub strips: Vec<[i32; 4]>,
    }
    impl Sheet {
        pub fn new(w: i32, h: i32) -> Sheet {
            Sheet { w, h, px: vec![0xFFFFFF; (w * h) as usize], strips: vec![] }
        }
        pub fn at(&self, x: i32, y: i32) -> u32 {
            self.px[(y * self.w + x) as usize]
        }
    }
    impl Sink for Sheet {
        fn strip(&mut self, px: &[u8], w: usize, h: usize, at: [i32; 4]) -> Result<(), String> {
            let stride = (w * 3 + 3) & !3;
            assert_eq!(px.len(), stride * h);
            self.strips.push(at);
            for y in at[1].max(0)..(at[1] + at[3]).min(self.h) {
                for x in at[0].max(0)..(at[0] + at[2]).min(self.w) {
                    let (sx, sy) = ((x - at[0]) as usize * w / at[2] as usize, (y - at[1]) as usize * h / at[3] as usize);
                    let i = sy * stride + sx * 3;
                    self.px[(y * self.w + x) as usize] = u32::from_be_bytes([0, px[i + 2], px[i + 1], px[i]]);
                }
            }
            Ok(())
        }
    }
    /// An inch square, red, at an inch from the corner of an A4, and a blue line at the foot.
    #[test]
    fn what_can_be_seen_of_a_strip() {
        let v = |at| visible(at, (100, 200));
        assert!(v([-10, -10, 11, 11]) && v([99, 199, 5, 5]) && v([-50, 0, 500, 1]));
        assert!(!v([-10, 0, 10, 5]) && !v([0, 200, 100, 5]) && !v([0, 5, 100, 0]) && !v([i32::MAX, 0, i32::MAX, 9]));
    }
    pub fn sample() -> Page {
        let commands = vec![Command::Rect { x: 72., y: 72., w: 72., h: 72., color: 0xFF0000 }, Command::Rect { x: 0., y: 820., w: 595., h: 10., color: 0x0000FF }];
        Page { width: 595.3, height: 841.9, commands, ..Default::default() }
    }

    #[test]
    fn a_page_in_strips_is_the_page() {
        // A4 at 300 dpi, with 5 mm that cannot be printed.
        let paper = Paper { dpi: (300., 300.), size: (2480, 3508), origin: (59, 59) };
        let mut s = Sheet::new(2480 - 118, 3508 - 118);
        page(&sample(), &paper, false, &mut Painter::default(), &mut s, &|| false).unwrap();
        // The blank middle is not sent.
        assert_eq!(s.strips.len(), 2, "{:?}", s.strips);
        assert!(s.strips.iter().map(|t| t[3]).sum::<i32>() < 500);
        for (x, y, c) in [(300, 300, 0xFF0000), (599, 599, 0xFF0000), (298, 400, 0xFFFFFF), (601, 400, 0xFFFFFF), (400, 298, 0xFFFFFF), (1000, 3430, 0x0000FF), (1000, 3400, 0xFFFFFF)] {
            assert_eq!(s.at(x - 59, y - 59), c, "{x},{y}");
        }
    }
    #[test]
    fn strips_meet_whatever_the_dots_are() {
        // Twice as many dots down as across, and a page dark from top to bottom.
        let paper = Paper { dpi: (600., 1200.), size: (4961, 14031), origin: (0, 0) };
        let p = Page { width: 595.3, height: 841.9, commands: vec![Command::Rect { x: 0., y: 0., w: 600., h: 900., color: 0x102030 }], ..Default::default() };
        struct Edges(i32);
        impl Sink for Edges {
            fn strip(&mut self, _: &[u8], w: usize, h: usize, at: [i32; 4]) -> Result<(), String> {
                assert!(w * h <= STRIP);
                assert_eq!((at[0], at[1], at[2]), (0, self.0, 4961));
                self.0 += at[3];
                Ok(())
            }
        }
        let mut e = Edges(0);
        page(&p, &paper, false, &mut Painter::default(), &mut e, &|| false).unwrap();
        assert!((e.0 - 14031).abs() <= 2, "{}", e.0);
    }
    #[test]
    fn greys_and_cancelling() {
        let paper = Paper { dpi: (72., 72.), size: (595, 842), origin: (0, 0) };
        let mut s = Sheet::new(595, 842);
        page(&sample(), &paper, true, &mut Painter::default(), &mut s, &|| false).unwrap();
        assert_eq!(s.at(100, 100), 0x4C4C4C);
        assert_eq!(page(&sample(), &paper, true, &mut Painter::default(), &mut s, &|| true), Err("cancelado".into()));
    }
    #[test]
    fn made_to_fit_only_when_the_paper_is_smaller() {
        let a4 = (595.3, 841.9);
        let p = Paper { dpi: (600., 600.), size: (4958, 7017), origin: (100, 100) };
        assert_eq!(place(a4, &p), Place { k: 600. / 72., step: (1., 1.), at: (-100., -100.) });
        // An A5 sheet: half the area, centred.
        let q = place(a4, &Paper { size: (3496, 4961), ..p });
        assert!((q.k - 600. / 72. * 0.705).abs() < 0.02, "{q:?}");
        // On a larger one it is centred at its own size.
        let r = place(a4, &Paper { size: (7016, 9921), ..p });
        assert_eq!(r.k, 600. / 72.);
        assert!((r.at.0 - 928.).abs() < 2. && (r.at.1 - 1353.).abs() < 2., "{r:?}");
    }
    #[test]
    fn copies_by_the_printer_or_by_us() {
        let v = |s: &[i32]| s.iter().map(|i| usize::try_from(*i).ok()).collect::<Vec<_>>();
        assert_eq!(copies(3, 4, true, true, true), (4, v(&[0, 1, 2])));
        assert_eq!(copies(2, 2, true, false, false), (1, v(&[0, 1, 0, 1])));
        assert_eq!(copies(2, 2, false, false, false), (1, v(&[0, 0, 1, 1])));
        // On both sides, an odd copy ends with a blank side.
        assert_eq!(copies(3, 2, true, true, false), (1, v(&[0, 1, 2, -1, 0, 1, 2, -1])));
        assert_eq!(copies(3, 2, false, true, false), (1, v(&[0, 1, 0, 1, 2, -1, 2, -1])));
    }
}

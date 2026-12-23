//! Text with several formats on one or more lines, for cells and the interface.
use ooxml::light_sort::LightSort as _;
use render::{Face, Shape, Fonts, Command, Dash};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Run {
    pub text: String,
    pub face: Arc<Face>,
    pub size: f32,
    pub color: u32,
    pub underline: bool,
    pub strike: bool,
    /// Fraction of the font size by which the baseline is raised.
    pub rise: f32,
}
#[derive(Clone, Debug)]
struct Piece {
    x: f32,
    width: f32,
    run: usize,
    /// Its place in the text of the line, once put in visual order.
    at: usize,
    shape: Arc<Shape>,
}
#[derive(Clone, Debug, Default)]
pub struct Line {
    pieces: Vec<Piece>,
    pub width: f32,
    pub asc: f32,
    pub desc: f32,
    /// Right to left: the text begins with Arabic, Hebrew... and its pieces go from right to left.
    pub rtl: bool,
    /// Its paragraph goes on in the next line.
    pub goes_on: bool,
}
impl Line {
    /// Opens the spaces so that the text reaches `width`, if it is not the last line of its
    /// paragraph. One with Arabic or Hebrew stays as it is.
    pub fn justify(&mut self, width: f32) {
        if !self.goes_on || self.rtl || self.pieces.iter().any(|p| render::bidi::has_rtl(&p.shape.text)) {
            return;
        }
        // The spaces at the end of the line do not count.
        let Some(last) = self.pieces.iter().rposition(|p| !p.shape.text.trim_end().is_empty()) else { return };
        let Some(first) = self.pieces.iter().position(|p| !p.shape.text.trim_end().is_empty()) else { return };
        let gap = |p: &Piece| p.shape.text.ends_with(' ');
        let gaps = self.pieces[first..last].iter().filter(|p| gap(p)).count();
        let p = &self.pieces[last];
        let text = &*p.shape.text;
        let end = p.x + p.width * p.shape.x_of(text.trim_end().len()) / p.shape.width.max(f32::MIN_POSITIVE);
        let more = (width - end) / gaps.max(1) as f32;
        if gaps == 0 || more <= 0. {
            return;
        }
        let mut dx = 0.;
        for (i, p) in self.pieces.iter_mut().enumerate() {
            p.x += dx;
            if (first..last).contains(&i) && gap(p) {
                p.width += more;
                dx += more;
            }
        }
        self.width = width;
    }
    pub fn height(&self) -> f32 {
        self.asc + self.desc
    }
    #[cfg(test)]
    /// Pieces of the line in order: run, x from the line start, and shaped text.
    pub fn chunks(&self) -> impl Iterator<Item = (usize, f32, &Arc<Shape>)> {
        self.pieces.iter().map(|p| (p.run, p.x, &p.shape))
    }
    /// The same, in the order of the text.
    pub fn logical(&self) -> Vec<(usize, f32, &Arc<Shape>)> {
        let mut v: Vec<&Piece> = self.pieces.iter().collect();
        v.light_sort_by_key(|p| p.at);
        v.into_iter().map(|p| (p.run, p.x, &p.shape)).collect()
    }
    pub fn paint(&self, t: &[Run], x: f32, base: f32, o: &mut Vec<Command>) {
        for p in &self.pieces {
            let t = &t[p.run];
            let y = base - t.rise * t.size;
            o.push(Command::Text { x: x + p.x, y, size: t.size, color: t.color, shape: p.shape.clone(), rotation: 0. });
            let mut rule = |y| {
                let g = (t.size / 15.).max(0.6);
                o.push(Command::Line { x0: x + p.x, y0: y, x1: x + p.x + p.width, y1: y, thickness: g, color: t.color, dash: Dash::Solid });
            };
            if t.underline {
                rule(base + t.size * 0.12);
            }
            if t.strike {
                rule(y - t.size * 0.27);
            }
        }
    }
    fn measure(&mut self, t: &[Run], default: usize) {
        let m = |s: &mut Self, t: &Run| {
            s.asc = s.asc.max((t.face.ascent + t.face.line_gap + t.rise.max(0.)) * t.size);
            s.desc = s.desc.max((t.face.descent - t.rise.min(0.)) * t.size);
        };
        if self.pieces.is_empty() {
            if let Some(t) = t.get(default) {
                m(self, t);
            }
        }
        for i in 0..self.pieces.len() {
            m(self, &t[self.pieces[i].run]);
        }
        self.width = self.pieces.last().map_or(0., |p| p.x + p.width);
    }
}

/// Splits into lines. Without `width`, line breaks do not count.
/// Stops splitting once it goes past `cap` in height: the rest would not be seen.
pub fn compose(t: &[Run], width: Option<f32>, cap: f32, f: &mut Fonts) -> Vec<Line> {
    const MAX: usize = 2000;
    let mut height = 0f32;
    let mut v = vec![Line::default()];
    let mut x = 0.;
    for (k, r) in t.iter().enumerate() {
        let Some(w) = width else {
            // Nearly every cell of a sheet comes this way: short and without breaks, as it is.
            let clean: String;
            let s = if r.text.len() <= 4000 && !r.text.bytes().any(|b| b == b'\n' || b == b'\r') {
                &r.text
            } else {
                clean = r.text.chars().filter(|c| *c != '\n' && *c != '\r').take(4000).collect();
                &clean
            };
            if !s.is_empty() {
                let shape = shaped(f, &r.face, s);
                let a = shape.width * r.size;
                v[0].pieces.push(Piece { x, width: a, run: k, at: 0, shape });
                x += a;
            }
            continue;
        };
        for (i, paragraph) in r.text.split('\n').enumerate() {
            if v.len() > MAX || height > cap {
                break;
            }
            if i > 0 {
                let u = v.last_mut().expect("hay línea");
                u.measure(t, k);
                height += u.height();
                v.push(Line::default());
                x = 0.;
            }
            for word in paragraph.trim_end_matches('\r').split_inclusive(|c| c == ' ' || c == '-') {
                let mut rest = word;
                // A huge word is measured in pieces, always longer than a line.
                let chunk = ((w / r.size.max(0.1)) as usize * 4 + 8).clamp(16, 1000);
                while !rest.is_empty() && v.len() <= MAX && height <= cap {
                    let cut = rest.char_indices().nth(chunk).map_or(rest.len(), |c| c.0);
                    let (all, queue) = (rest, &rest[cut..]);
                    let rest_text = &all[..cut];
                    let shape = shaped(f, &r.face, rest_text);
                    let a = shape.width * r.size;
                    let sin = if rest_text.ends_with(' ') { f.width(&r.face, rest_text.trim_end()) * r.size } else { a };
                    let mut put = |x: &mut f32, shape: Arc<Shape>, a| {
                        v.last_mut().expect("hay línea").pieces.push(Piece { x: *x, width: a, run: k, at: 0, shape });
                        *x += a;
                    };
                    if x + sin <= w + 0.01 {
                        put(&mut x, shape, a);
                        rest = queue;
                        continue;
                    }
                    if x > 0. {
                        let u = v.last_mut().expect("hay línea");
                        u.measure(t, k);
                        u.goes_on = true;
                        height += u.height();
                        v.push(Line::default());
                        x = 0.;
                        continue;
                    }
                    let mut b = shape.byte_at((w / r.size - 0.3).max(0.));
                    b = b.min(rest_text.len());
                    while b > 0 && !rest.is_char_boundary(b) {
                        b -= 1;
                    }
                    let b = if b == 0 { rest.chars().next().map_or(1, char::len_utf8) } else { b };
                    let shape = shaped(f, &r.face, &rest[..b]);
                    let a = shape.width * r.size;
                    put(&mut x, shape, a);
                    rest = &rest[b..];
                }
            }
        }
    }
    v.last_mut().expect("hay línea").measure(t, t.len().saturating_sub(1));
    if t.iter().any(|r| render::bidi::has_rtl(&r.text)) {
        bidi_order(t, &mut v, f);
    }
    v
}

/// Shaped in the direction of its text: Latin text takes the cached path.
fn shaped(f: &mut Fonts, face: &Arc<Face>, s: &str) -> Arc<Shape> {
    if render::bidi::has_rtl(s) { f.shape_line(face, s, None) } else { f.shape_text(face, s) }
}

/// Puts the pieces of each line in visual order (UAX #9 on the line, with the direction of
/// the first strong letter of the whole text).
fn bidi_order(t: &[Run], v: &mut [Line], f: &mut Fonts) {
    let all: String = t.iter().map(|r| r.text.as_str()).collect();
    let (base, _) = render::bidi::levels(&all, None);
    for l in v.iter_mut() {
        l.rtl = base == 1;
        if l.pieces.len() < 2 && base == 0 {
            continue;
        }
        let text: String = l.pieces.iter().map(|p| &*p.shape.text).collect();
        let (_, mut levels) = render::bidi::levels(&text, Some(base == 1));
        render::bidi::reset_trailing(&text, &mut levels, base);
        // Cut where the level changes: brackets are mirrored and numbers are not.
        let mut parts: Vec<(Piece, u8)> = Vec::with_capacity(l.pieces.len());
        let mut at = 0;
        for p in l.pieces.drain(..) {
            let s = &*p.shape.text;
            for (a, b, level) in render::bidi::runs(s, &levels[at..at + s.len()]) {
                let shape = f.shape_dir(&t[p.run].face, &s[a..b], true, level % 2 == 1);
                parts.push((Piece { x: 0., width: shape.width * t[p.run].size, run: p.run, at: at + a, shape }, level));
            }
            at += s.len();
        }
        let order = render::bidi::visual(&parts.iter().map(|p| p.1).collect::<Vec<_>>());
        let mut x = 0.;
        let mut pieces = Vec::with_capacity(parts.len());
        for i in order {
            let mut p = parts[i].0.clone();
            p.x = x;
            x += p.width;
            pieces.push(p);
        }
        l.pieces = pieces;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn right_to_left_words_go_from_right_to_left() {
        let mut f = Fonts::default();
        let t = vec![Run { text: "שלום עולם abc".into(), face: f.find("DejaVu Sans", false, false), size: 15., color: 0, underline: false, strike: false, rise: 0. }];
        for width in [None, Some(500.)] {
            let v = compose(&t, width, 100., &mut f);
            assert!(v[0].rtl);
            let x = |w: &str| v[0].chunks().find(|c| c.2.text.contains(w)).map(|c| c.1).unwrap();
            if width.is_some() {
                assert!(x("שלום") > x("עולם") && x("עולם") > x("abc"), "{} {} {}", x("שלום"), x("עולם"), x("abc"));
            }
        }
        // Latin text does not change.
        let t = vec![Run { text: "uno dos".into(), ..t[0].clone() }];
        let v = compose(&t, Some(500.), 100., &mut f);
        assert!(!v[0].rtl && v[0].chunks().next().unwrap().1 == 0.);
    }
    fn run(s: &str, f: &mut Fonts) -> Vec<Run> {
        vec![Run { text: s.into(), face: f.find("Carlito", false, false), size: 15., color: 0, underline: false, strike: false, rise: 0. }]
    }
    #[test]
    fn brackets_and_words_of_a_line_in_runs() {
        let mut f = Fonts::default();
        // As LibreOffice writes them: the bracket is a run of its own.
        let mut t = run("תפוח ", &mut f);
        for s in ["(", "אדום", ")", " (hello world)"] {
            t.push(Run { text: s.into(), ..t[0].clone() });
        }
        let v = compose(&t, Some(900.), 100., &mut f);
        let c: Vec<_> = v[0].chunks().collect();
        let x = |s: &str, k: usize| c.iter().find(|p| p.0 == k && p.2.text.contains(s)).unwrap_or_else(|| panic!("{s}")).1;
        assert!(x("(", 1) > x("אדום", 2) && x("אדום", 2) > x(")", 3));
        assert!(x("hello", 4) < x("world", 4));
        // The opening one is drawn with the glyph of the closing one.
        let glyph = |k: usize| c.iter().find(|p| p.0 == k).unwrap().2.glyphs[0].id;
        assert_eq!(glyph(1), f.shape_text(&t[0].face, ")").glyphs[0].id);
        let said: String = v[0].logical().iter().map(|p| &*p.2.text).collect();
        assert_eq!(said, "תפוח (אדום) (hello world)");
    }
    #[test]
    fn spaces_open_up_to_the_width() {
        let mut f = Fonts::default();
        let mut t = run("uno dos  tres cuatro cinco\nseis siete ocho nueve diez", &mut f);
        t.push(Run { text: "; once doce trece".into(), underline: true, ..t[0].clone() });
        let w = 90.;
        let mut v = compose(&t, Some(w), 1000., &mut f);
        let before = v.clone();
        v.iter_mut().for_each(|l| l.justify(w));
        assert!(v.iter().filter(|l| l.goes_on).count() >= 3 && !v.last().unwrap().goes_on);
        for (l, b) in v.iter().zip(&before) {
            let end = |l: &Line| l.pieces.iter().filter(|p| !p.shape.text.trim().is_empty()).map(|p| p.x + p.shape.x_of(p.shape.text.trim_end().len()) * 15.).fold(0., f32::max);
            let words = l.pieces.iter().filter(|p| !p.shape.text.trim().is_empty()).count();
            if l.goes_on && words > 1 {
                assert!((end(l) - w).abs() < 0.1, "{}", end(l));
            } else {
                assert_eq!((end(l), l.width), (end(b), b.width));
            }
            assert_eq!(l.pieces[0].x, 0.);
        }
        // Without spaces, or in Hebrew, as it was.
        for s in ["abcdefghijklmnopqrstuvwxyz".repeat(3), "שלום עולם שלום עולם שלום עולם".into()] {
            let t = run(&s, &mut f);
            let mut v = compose(&t, Some(w), 1000., &mut f);
            let before: Vec<f32> = v.iter().map(|l| l.width).collect();
            v.iter_mut().for_each(|l| l.justify(w));
            assert_eq!(v.iter().map(|l| l.width).collect::<Vec<_>>(), before);
        }
    }
    #[test]
    fn huge_word() {
        let mut f = Fonts::default();
        let t = run(&"QUJDRE".repeat(5000), &mut f);
        let i = testdir::CpuTimer::start();
        let v = compose(&t, Some(80.), 30., &mut f);
        assert!((2..5).contains(&v.len()) && v.iter().all(|l| l.width <= 80.1));
        let v = compose(&t, Some(80.), f32::INFINITY, &mut f);
        assert!(v.len() > 1000 && v.iter().all(|l| l.width <= 80.1));
        assert!(i.elapsed().as_secs() < 5);
    }
    #[test]
    fn loses_no_letters() {
        let mut f = Fonts::default();
        let s = format!("iii {} fin\nñandú-{}", "i".repeat(300), "ñ".repeat(90));
        let t = run(&s, &mut f);
        let v = compose(&t, Some(60.), f32::INFINITY, &mut f);
        let u: String = v.iter().flat_map(|l| l.pieces.iter().map(|p| p.shape.text.to_string())).collect();
        assert_eq!(u, s.replace('\n', ""));
    }
}

//! Letters the fonts taken from a PDF lack. Those fonts have only the letters the PDF uses: when
//! one that is not there is written, its whole line goes to an installed font like it (same kind,
//! weight and slant, the closest widths), spaced as the original was, instead of that letter
//! alone. It is part of the change that wrote it: undoing one undoes the other.
use ooxml::light_sort::LightSort as _;
use super::*;
use render::fonts::without_mark;
use render::Face;
use std::collections::{BTreeMap, HashMap};

/// Installed fonts tried, by kind. Those that are not there cost only a look.
const SANS: &[&str] = &["Liberation Sans", "Arial", "Carlito", "DejaVu Sans", "Verdana", "Noto Sans", "Open Sans", "Roboto", "Liberation Sans Narrow", "Arial Narrow", "DejaVu Sans Condensed", "Tahoma", "Trebuchet MS", "Segoe UI", "Ubuntu", "Cantarell"];
const SERIF: &[&str] = &["Liberation Serif", "Times New Roman", "Caladea", "DejaVu Serif", "Georgia", "Noto Serif", "Garamond", "EB Garamond", "Palatino Linotype", "Book Antiqua"];
const FIXED: &[&str] = &["Liberation Mono", "Courier New", "DejaVu Sans Mono", "Consolas", "Noto Sans Mono", "Menlo"];
/// In the program itself, installed or not.
const BUNDLED: [&str; 2] = ["Carlito", "Caladea"];
/// Letters whose widths are compared.
const SAMPLE: &str = "etaoinsrlcdumpbvghfyqxzjkwETAOINSRLCDMP0123456789.,";
/// The most the space between letters changes, in parts of the size.
const MAX_SPACING: f32 = 0.08;
/// Kinds of letters named in the notice.
const MAX_NAMED: usize = 8;

/// What the last change did to the fonts, to tell it.
#[derive(Clone, Debug, PartialEq)]
pub struct Swapped {
    /// The font of the PDF, without its mark, and the one used.
    pub from: String,
    pub to: String,
    pub lacking: String,
}

/// A font of the PDF as a text asks for it.
type Asked = (String, bool, bool);

/// Texts that changed (slide, shape and body), each as it was before.
type Changed = BTreeMap<(usize, u32, u32), Option<Elem>>;
/// Where the lines of a body are: paragraph and line, and the bytes of each.
type Lines = BTreeMap<(usize, usize), (usize, usize)>;

#[derive(Default)]
pub(super) struct StandIns {
    /// To look for fonts: made when the first letter is missing.
    fonts: Option<Box<Fonts>>,
    /// The fonts that may take the place of each, best first.
    known: HashMap<Asked, Vec<(String, Arc<Face>)>>,
    /// Advances of the letters of a font, in ems.
    widths: HashMap<(u64, char), f32>,
    /// While many texts change, those that did: they are looked at together at the end.
    waiting: Option<Changed>,
    swapped: Option<Swapped>,
}

impl StandIns {
    fn width(&mut self, f: &Arc<Face>, c: char) -> f32 {
        if self.widths.len() > 20_000 {
            self.widths.clear();
        }
        let fonts = self.fonts.get_or_insert_with(Default::default);
        *self.widths.entry((f.key, c)).or_insert_with(|| fonts.shape_text(f, c.encode_utf8(&mut [0; 4])).width)
    }
    /// The installed fonts like `own`, the closest first; the one of the same name before all.
    fn like(&mut self, asked: &Asked, own: &Arc<Face>, kind: Option<&str>) -> Vec<(String, Arc<Face>)> {
        if let Some(v) = self.known.get(asked) {
            return v.clone();
        }
        let base = without_mark(&asked.0).to_string();
        let list = match kind {
            Some("monospace") => FIXED,
            Some("serif") => SERIF,
            _ => SANS,
        };
        let fonts = self.fonts.get_or_insert_with(Default::default);
        let mut found: Vec<(f32, String, Arc<Face>)> = vec![];
        for (k, n) in std::iter::once(base.as_str()).chain(list.iter().copied()).chain(BUNDLED).enumerate() {
            if found.iter().any(|x| x.1.eq_ignore_ascii_case(n)) || !BUNDLED.contains(&n) && fonts.exact(n).is_none() {
                continue;
            }
            let f = fonts.find(n, asked.1, asked.2);
            // The two at the end are there only so that there is always one.
            let start = if k == 0 { -10. } else if k > list.len() { 1. } else { 0. };
            found.push((start + if f.fake_bold || f.fake_italic { 0.02 } else { 0. }, n.to_string(), f));
        }
        let sample: Vec<char> = SAMPLE.chars().filter(|c| own.has(*c)).collect();
        for x in &mut found {
            let apart: f32 = sample.iter().map(|c| (self.width(own, *c) - self.width(&x.2, *c)).abs()).sum();
            x.0 += apart / sample.len().max(1) as f32;
        }
        found.light_sort_by(|a, b| a.0.total_cmp(&b.0));
        let v: Vec<_> = found.into_iter().map(|x| (x.1, x.2)).collect();
        self.known.insert(asked.clone(), v.clone());
        v
    }
}

fn drawn(c: char) -> bool {
    !(c.is_whitespace() || c.is_control() || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}'))
}
fn yes(e: &Elem, k: &str) -> bool {
    matches!(e.attr(k).as_deref(), Some("1" | "true"))
}
/// The font of a PDF some letters ask for.
fn asked(rpr: &Elem) -> Option<Asked> {
    let n = rpr.child("latin")?.attr("typeface")?;
    (without_mark(&n) != n).then(|| (n, yes(rpr, "b"), yes(rpr, "i")))
}
/// The letters of a run as they are drawn.
fn shown(r: &Elem, t: &str) -> String {
    let caps = r.child("rPr").and_then(|p| p.attr("cap")).is_some_and(|c| c != "none");
    if caps { t.to_uppercase() } else { t.to_string() }
}
/// The word around a byte.
fn word(t: &str, at: usize) -> (usize, usize) {
    let from = t[..at].rfind(char::is_whitespace).map_or(0, |i| i + t[i..].chars().next().map_or(1, char::len_utf8));
    (from, t[at..].find(char::is_whitespace).map_or(t.len(), |i| at + i))
}

/// Where the line of a paragraph that changed would be now, had it not been laid out again.
fn grown(old: &str, rows: impl Iterator<Item = (usize, usize)>, new: &str) -> Option<(usize, usize)> {
    let from: usize = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).map(|x| x.0.len_utf8()).sum();
    let tail: usize = old[from..].chars().rev().zip(new[from..].chars().rev()).take_while(|(a, b)| a == b).map(|x| x.0.len_utf8()).sum();
    // Only if all that changed was in one; between two, it is of the one that starts there.
    let row = rows.filter(|r| r.0 <= from && old.len() - tail <= r.1).last()?;
    Some((row.0, (row.1 + new.len()).saturating_sub(old.len())))
}

/// What changes in a paragraph: where, which fonts and what takes their place.
struct Change {
    ranges: Vec<(usize, usize)>,
    fonts: Vec<(Asked, Arc<Face>, String, Arc<Face>)>,
}

impl Editor {
    /// What the last change did to the fonts of a PDF, once.
    pub fn swapped_fonts(&mut self) -> Option<Swapped> {
        self.stand_in.swapped.take()
    }
    /// A group of changes to many texts, whose fonts are looked at together when all are done.
    pub(super) fn fonts_at_the_end<T>(&mut self, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        self.at_once(|e| {
            e.stand_in.waiting = Some(Default::default());
            let r = f(e);
            let all = e.stand_in.waiting.take().unwrap_or_default();
            if r.is_ok() && !all.is_empty() {
                e.make(None, |e| {
                    e.complete(all);
                    Ok(())
                })?;
            }
            r
        })
    }
    /// After a text changes: the lines with letters their font lacks go to one like it.
    pub(super) fn complete_fonts(&mut self, i: usize, shape: u32, body: u32, before: Option<Elem>) {
        if !self.reader.cache.own_fonts.from_pdf {
            return;
        }
        match &mut self.stand_in.waiting {
            Some(w) => drop(w.entry((i, shape, body)).or_insert(before)),
            None => self.complete([((i, shape, body), before)].into()),
        }
    }

    /// A text about to change, if its fonts may have to be looked at then. In a group of changes,
    /// only as it was before the first.
    pub(super) fn body_of_pdf(&mut self, i: usize, shape: u32, body: u32) -> Option<Elem> {
        if !self.reader.cache.own_fonts.from_pdf || self.stand_in.waiting.as_ref().is_some_and(|w| w.contains_key(&(i, shape, body))) {
            return None;
        }
        self.xml(i).ok()?.0.root.find(body).cloned()
    }

    fn own_face(&mut self, a: &Asked) -> Option<Arc<Face>> {
        let fonts = self.stand_in.fonts.get_or_insert_with(Default::default);
        self.reader.cache.own_fonts.face(fonts, &mut self.q, &a.0, a.1, a.2)
    }

    /// The letters of a body its fonts lack and others have: paragraph, byte and font.
    fn lacking(&mut self, i: usize, body: u32) -> Vec<(usize, usize, Asked, char)> {
        let mut out = vec![];
        let mut texts: Vec<(usize, usize, Asked, String)> = vec![];
        let Some(tx) = self.xml(i).ok().and_then(|x| x.0.root.find(body)) else { return out };
        for (k, p) in tx.elems().filter(|e| e.is("p")).enumerate() {
            let mut at = 0;
            for r in p.elems() {
                let n = text_edit::child_len(r);
                if let Some(a) = r.child("rPr").and_then(asked).filter(|_| r.is("r")) {
                    texts.push((k, at, a, r.child("t").map_or(String::new(), |t| t.text())));
                }
                at += n;
            }
        }
        // Each font once, and each letter of it.
        let mut faces: HashMap<Asked, Option<Arc<Face>>> = HashMap::new();
        let mut had: HashMap<(u64, char), bool> = HashMap::new();
        for (k, at, a, t) in texts {
            let own = match faces.get(&a) {
                Some(f) => f.clone(),
                None => {
                    let f = self.own_face(&a);
                    faces.insert(a.clone(), f.clone());
                    f
                }
            };
            let Some(own) = own else { continue };
            for (b, c) in t.char_indices().filter(|x| drawn(x.1)) {
                let gone = *had.entry((own.key, c)).or_insert_with(|| {
                    // One nobody has stays as it is, alone.
                    !own.has(c) && {
                        let kind = self.reader.cache.own_fonts.kind(&a.0);
                        self.stand_in.like(&a, &own, kind).iter().any(|f| f.1.has(c))
                    }
                });
                if gone {
                    out.push((k, at + b, a.clone(), c));
                }
            }
        }
        out
    }

    fn complete(&mut self, all: Changed) {
        let mut slides: BTreeMap<usize, Vec<(u32, u32, Vec<(usize, usize, Asked, char)>, Option<Elem>)>> = BTreeMap::new();
        for ((i, shape, body), before) in all {
            let l = self.lacking(i, body);
            if !l.is_empty() {
                slides.entry(i).or_default().push((shape, body, l, before));
            }
        }
        for (i, bodies) in slides {
            let ids: Vec<_> = bodies.iter().map(|b| (b.0, b.1)).collect();
            let mut lines = self.lines(i, &ids);
            // The words that no longer fit in a line that grew went to the next one, and are of it too.
            let (mut parts, mut old) = (vec![], vec![]);
            for (_, body, l, before) in bodies {
                parts.push((body, l));
                old.extend(before.map(|b| (body, b)));
            }
            self.exchange(i, &mut old);
            let mut lines_before = self.lines(i, &ids);
            self.exchange(i, &mut old);
            let old: HashMap<u32, Elem> = old.into_iter().collect();
            for (body, l) in parts {
                let before = old.get(&body).map(|b| (b.elems().filter(|e| e.is("p")).map(text_edit::logical).collect(), lines_before.remove(&body).unwrap_or_default()));
                self.swap(i, body, l, lines.remove(&body).unwrap_or_default(), before);
            }
        }
    }

    /// Puts those bodies in the slide, and leaves in their place the ones it had.
    fn exchange(&mut self, i: usize, bodies: &mut [(u32, Elem)]) {
        let Ok(x) = self.touch(i) else { return };
        for (id, b) in bodies {
            if let Some(e) = x.0.root.find_mut(*id) {
                std::mem::swap(e, b);
            }
        }
    }

    /// Where the lines of some texts of a slide are, by body: paragraph, and the bytes of each.
    fn lines(&mut self, i: usize, bodies: &[(u32, u32)]) -> HashMap<u32, Lines> {
        let mut out: HashMap<u32, Lines> = HashMap::new();
        let mut fonts = self.stand_in.fonts.take().unwrap_or_default();
        // One alone, or the slide once for all of them.
        let views = match bodies {
            [(shape, _)] => self.draw_shape(i, *shape, &mut fonts).map(|x| vec![x.1]),
            _ => self.draw_every(i, &mut fonts).map(|x| x.1),
        };
        self.stand_in.fonts = Some(fonts);
        let wanted: BTreeSet<u32> = bodies.iter().map(|b| b.1).collect();
        for v in views.unwrap_or_default() {
            for t in v.text.iter().chain(v.cells.iter().map(|c| &c.text)).filter(|t| wanted.contains(&t.body)) {
                let o = out.entry(t.body).or_default();
                for c in &t.checkpoints {
                    let x = o.entry((c.para, c.line)).or_insert((c.begin, c.end));
                    *x = (x.0.min(c.begin), x.1.max(c.end));
                }
            }
        }
        out
    }

    fn swap(&mut self, i: usize, body: u32, lacking: Vec<(usize, usize, Asked, char)>, lines: Lines, before: Option<(Vec<String>, Lines)>) {
        let mut by_para: BTreeMap<usize, Vec<(usize, Asked, char)>> = BTreeMap::new();
        for (p, at, a, c) in lacking {
            by_para.entry(p).or_default().push((at, a, c));
        }
        // With other paragraphs, which one each was is not known.
        let before = before.filter(|b| self.xml(i).ok().and_then(|x| x.0.root.find(body)).is_some_and(|t| t.elems().filter(|e| e.is("p")).count() == b.0.len()));
        let mut changes: BTreeMap<usize, Change> = BTreeMap::new();
        for (p, v) in by_para {
            let rows: Vec<(usize, usize)> = lines.range((p, 0)..=(p, usize::MAX)).map(|x| *x.1).collect();
            let text = self.logical(i, body, p);
            let grown = before.as_ref().and_then(|(t, l)| grown(t.get(p)?, l.range((p, 0)..=(p, usize::MAX)).map(|x| *x.1), &text));
            let mut c = Change { ranges: vec![], fonts: vec![] };
            let mut letters: Vec<(Asked, BTreeSet<char>)> = vec![];
            for (at, a, ch) in v {
                if c.ranges.last().is_none_or(|r| r.1 <= at) {
                    let k = rows.partition_point(|r| r.1 <= at);
                    let row = rows.get(k).copied().filter(|r| r.0 <= at).unwrap_or_else(|| word(&text, whole(&text, at)));
                    c.ranges.push(match grown {
                        Some(g) if g.0 <= at && at < g.1 => (row.0, row.1.max(g.1)),
                        _ => row,
                    });
                }
                match letters.iter_mut().find(|x| x.0 == a) {
                    Some(x) => drop(x.1.insert(ch)),
                    None => letters.push((a, [ch].into())),
                }
            }
            for (a, chars) in letters {
                let Some(own) = self.own_face(&a) else { continue };
                let kind = self.reader.cache.own_fonts.kind(&a.0);
                let v = self.stand_in.like(&a, &own, kind);
                // The first of those that have the most of them.
                let Some((name, face)) = v.into_iter().rev().max_by_key(|f| chars.iter().filter(|c| f.1.has(**c)).count()) else { continue };
                self.stand_in.swapped = Some(Swapped { from: without_mark(&a.0).into(), to: name.clone(), lacking: chars.iter().filter(|c| face.has(**c)).take(MAX_NAMED).collect() });
                c.fonts.push((a, own, name, face));
            }
            changes.insert(p, c);
        }
        self.write_swaps(i, body, changes);
    }

    fn write_swaps(&mut self, i: usize, body: u32, changes: BTreeMap<usize, Change>) {
        let Some(mut tx) = self.xml(i).ok().and_then(|x| x.0.root.find(body)).cloned() else { return };
        for (k, p) in tx.elems_mut().filter(|e| e.is("p")).enumerate() {
            let Some(c) = changes.get(&k) else { continue };
            let mut ranges = c.ranges.iter().copied().peekable();
            let mut at = 0;
            let mut children = Vec::with_capacity(p.children.len() + 2);
            for h in std::mem::take(&mut p.children) {
                let Child::E(r) = h else {
                    children.push(h);
                    continue;
                };
                let (from, until) = (at, at + text_edit::child_len(&r));
                at = until;
                while ranges.peek().is_some_and(|x| x.1 <= from && x.1 < until) {
                    ranges.next();
                }
                // Any piece of the same family: a PDF may have it in several.
                let font = r.child("rPr").and_then(asked).and_then(|a| c.fonts.iter().find(|f| without_mark(&f.0 .0) == without_mark(&a.0) && (f.0 .1, f.0 .2) == (a.1, a.2)));
                let end = r.is("endParaRPr") && ranges.peek().is_some_and(|x| x.1 >= from);
                let font = if end { asked(&r).and_then(|a| c.fonts.iter().find(|f| f.0 == a)) } else { font };
                let Some(font) = font.filter(|_| r.is("r") || end) else {
                    children.push(Child::E(r));
                    continue;
                };
                if end {
                    let mut r = r;
                    set_font(&mut r, &font.2, 0.);
                    children.push(Child::E(r));
                    continue;
                }
                let t = r.child("t").map_or(String::new(), |t| t.text());
                // Pieces with the new font and without it, in order.
                let mut pieces: Vec<(bool, usize, usize)> = vec![];
                for (b, ch) in t.char_indices() {
                    let e = b + ch.len_utf8();
                    while ranges.peek().is_some_and(|x| x.1 <= from + b) {
                        ranges.next();
                    }
                    let inside = ranges.peek().is_some_and(|x| x.0 <= from + b);
                    let new = inside && (font.3.has(ch) || !drawn(ch) && pieces.last().is_none_or(|p| p.0));
                    match pieces.last_mut().filter(|p| p.0 == new) {
                        Some(p) => p.2 = e,
                        None => pieces.push((new, b, e)),
                    }
                }
                for (new, a, b) in pieces {
                    let mut x = r.clone();
                    if let Some(e) = x.child_mut("t") {
                        e.set_text(&t[a..b]);
                    }
                    if let Some(e) = x.child_mut("rPr").filter(|_| new) {
                        // What the letters of the original took is what these take.
                        let (mut sum, mut n) = (0., 0);
                        for ch in shown(&r, &t[a..b]).chars().filter(|c| drawn(*c) && font.1.has(*c) && font.3.has(*c)) {
                            sum += self.stand_in.width(&font.1, ch) - self.stand_in.width(&font.3, ch);
                            n += 1;
                        }
                        set_font(e, &font.2, if n == 0 { 0. } else { sum / n as f32 });
                    }
                    children.push(Child::E(x));
                }
            }
            p.children = children;
        }
        let Ok(x) = self.touch(i) else { return };
        // The pieces of one run need an identifier each.
        tx.elems_mut().filter(|e| e.is("p")).for_each(|p| {
            let mut last = None;
            for r in p.elems_mut() {
                let id = r.id;
                if last == Some(id) {
                    *r = x.0.copy(r);
                }
                last = Some(id);
            }
        });
        if let Some(t) = x.0.root.find_mut(body) {
            *t = tx;
        }
    }
}

/// Gives letters another font, and `apart` more space after each, in ems.
fn set_font(rpr: &mut Elem, name: &str, apart: f32) {
    if let Some(l) = rpr.child_mut("latin") {
        l.set_attr("typeface", name);
    }
    let num = |k: &str, or: f32| rpr.attr(k).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(or);
    let more = apart.clamp(-MAX_SPACING, MAX_SPACING) * num("sz", 1800.);
    let spc = num("spc", 0.) + more;
    if more.abs() >= 1. {
        rpr.set_attr("spc", &(spc.round() as i64).to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::grown;

    #[test]
    fn where_a_line_that_changed_ends() {
        let (old, rows) = ("abc def ghi jkl", [(0, 8), (8, 15)]);
        let of = |new: &str| grown(old, rows.into_iter(), new);
        assert_eq!(of("abc xxxxxx def ghi jkl"), Some((0, 15)));
        // Where one ends and the next starts, it is of the next.
        assert_eq!(of("abc def zghi jkl"), Some((8, 16)));
        assert_eq!(of("abc def ghi jklz"), Some((8, 16)));
        assert_eq!(of("def ghi jkl"), Some((0, 4)));
        // In both, or with letters of several bytes.
        assert_eq!(of("abc z jkl"), None);
        assert_eq!(of("abc ñññ def ghi jkl"), Some((0, 15)));
        assert_eq!(grown("ñandú é", [(0, 9)].into_iter(), "ñandü é"), Some((0, 9)));
        assert_eq!((grown("", [].into_iter(), "z"), grown("", [(0, 0)].into_iter(), "z")), (None, Some((0, 1))));
    }
}

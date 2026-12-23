//! What PowerPoint 2000 and later keep apart from the text (numbered paragraphs), the ruler of a
//! text, and the date, footer and number that the slides take from their master.
use super::{child, children, Reader, Shape, Text};
use crate::reading::{u16_, u32_};

/// Fields whose text the slide gives.
pub(super) const DATE: &str = "date";
pub(super) const HEADER: &str = "header";
pub(super) const FOOTER: &str = "footer";

/// Scheme and first number of a numbered paragraph.
pub(super) type Number = Option<(u16, u16)>;
const MAX_ENTRIES: usize = 100_000;

/// Margin and indent of each level (`TextRulerAtom`).
pub(super) fn ruler(d: &[u8]) -> [(Option<i16>, Option<i16>); 5] {
    let mut v = [(None, None); 5];
    let mask = u32_(d, 0);
    let mut p = 4 + 2 * (mask & 2 != 0) as usize + 2 * (mask & 1 != 0) as usize;
    if mask & 4 != 0 {
        p += 2 + 4 * u16_(d, p) as usize;
    }
    let mut next = |bit: usize| {
        let there = mask >> bit & 1 != 0 && p + 2 <= d.len();
        let x = there.then(|| u16_(d, p) as i16);
        p += 2 * there as usize;
        x
    };
    for (k, x) in v.iter_mut().enumerate() {
        *x = (next(3 + k), next(8 + k));
    }
    v
}

/// What the tag `name` of a list of tags (0x1388) keeps.
/// `TextSIException`: the language of a stretch of text.
pub(super) fn language(l: &mut Reader) -> Option<&'static str> {
    let m = l.u32();
    let mut found = None;
    for b in [1, 2, 4, 0x40] {
        if m & b != 0 {
            let v = l.u16();
            if b == 2 {
                found = odf::text::language_of(v);
            }
        }
    }
    if m & 0x20 != 0 {
        l.u32();
    }
    if m & 0x200 != 0 {
        let n = l.u32() as usize;
        l.p = l.p.saturating_add(n.saturating_mul(4));
    }
    found
}
/// `TextSpecialInfoAtom`: characters and language of each stretch.
pub(super) fn languages(d: &[u8]) -> Vec<(u32, Option<&'static str>)> {
    let mut l = Reader { b: d, p: 0 };
    let mut v = vec![];
    while l.p < d.len() {
        let n = l.u32();
        let k = language(&mut l);
        if n == 0 || l.outside() {
            break;
        }
        v.push((n, k));
    }
    v
}

pub(super) fn tag<'a>(list: &'a [u8], name: &str) -> Option<&'a [u8]> {
    children(list).filter(|r| r.1 == 0x138A).find_map(|r| {
        let is = child(r.2, 0x0FBA).is_some_and(|n| crate::reading::utf16(&n[..n.len().min(64)]) == name);
        if is { child(r.2, 0x138B) } else { None }
    })
}

/// The numbering of the paragraphs in the data of a shape.
pub(super) fn entries(data: &[u8]) -> Option<Vec<Number>> {
    tag(child(data, 0x1388)?, "___PPT9").and_then(|d| child(d, 0x0FAC)).map(style)
}

/// `StyleTextProp9Atom`: of each entry only the numbering is taken.
fn style(d: &[u8]) -> Vec<Number> {
    let (mut v, mut p) = (vec![], 0);
    while p + 12 <= d.len() && v.len() < MAX_ENTRIES {
        let mask = u32_(d, p);
        p += 4;
        let mut two = |bit: u32| {
            let there = mask & bit != 0;
            p += 2 * there as usize;
            there.then(|| u16_(d, p - 2))
        };
        two(0x80_0000);
        let on = two(0x200_0000);
        let scheme = two(0x100_0000);
        if scheme.is_some() {
            p += 2;
        }
        let first = scheme.map(|_| u16_(d, p - 2));
        v.push(if on == Some(0) { None } else { scheme.zip(first).or(on.map(|_| (3, 1))) });
        p += 4 + 4 * (u32_(d, p) & 0x10_0000 != 0) as usize;
        let mask = u32_(d, p);
        p += 4;
        for (bit, size) in [(1, 2), (2, 2), (4, 2), (0x20, 4), (0x40, 2)] {
            p += size * (mask & bit != 0) as usize;
        }
        if mask & 0x200 != 0 {
            p = p.saturating_add(4 + 4 * u32_(d, p) as usize);
        }
    }
    v
}

/// The numbering of the texts that the document keeps apart from their slides.
pub(super) fn number_outline(document: &[u8], slides: &mut [(u32, u32, Vec<Text>)]) {
    let Some(d) = children(document).find(|r| r.1 == 0x07D0).and_then(|r| children(r.2).filter(|r| r.1 == 0x1388).find_map(|r| tag(r.2, "___PPT9"))) else { return };
    let mut at: Option<(u32, u32)> = None;
    let mut done: std::collections::HashMap<(u32, u32), usize> = Default::default();
    for (_, t, x) in child(d, 0x0FAE).map(children).into_iter().flatten() {
        match t {
            0x0FAF => {
                let k = (u32_(x, 0), u32_(x, 4));
                *done.entry(k).or_default() += 1;
                at = Some(k);
            }
            0x0FAC => {
                let Some(k) = at else { continue };
                let n = done[&k] - 1;
                if let Some(t) = slides.iter_mut().find(|s| s.1 == k.0).and_then(|s| s.2.iter_mut().filter(|t| t.kind == k.1).nth(n)) {
                    t.number(&style(x));
                }
            }
            _ => {}
        }
    }
}

impl Text {
    /// Gives each span the entry it asks for. They are counted in four bits, so they start again
    /// after sixteen.
    pub(super) fn number(&mut self, entries: &[Number]) {
        let (mut at, mut base, mut last) = (0u32, 0, 0);
        for (n, cf) in &self.cf {
            let entry = cf.extra.map(|e| {
                if e < last {
                    base += 16;
                }
                last = e;
                base + e as usize
            });
            self.numbers.push((at, entry.and_then(|e| entries.get(e).copied().flatten())));
            at = at.saturating_add(*n);
        }
    }
    /// The numbering of the paragraph that starts at `i`.
    pub(super) fn number_at(&self, i: u32) -> Number {
        self.numbers[..self.numbers.partition_point(|n| n.0 <= i)].last().and_then(|n| n.1)
    }
    /// Puts `new` where the field `name` is. Without anything to put, the text is left empty.
    fn write(&mut self, name: &str, new: Option<&[u16]>) {
        let Some(k) = self.fields.iter().position(|f| f.1 == name) else { return };
        let at = self.fields[k].0 as usize;
        self.fields.retain(|f| f.1 != name);
        if at >= self.chars.len() {
            return;
        }
        let new = new.unwrap_or(&[]);
        self.chars.splice(at..=at, new.iter().copied());
        let more = new.len() as i64 - 1;
        let grow = |n: &mut u32| *n = (*n as i64 + more).clamp(0, u32::MAX as i64) as u32;
        self.fields.iter_mut().filter(|f| f.0 as usize > at).for_each(|f| grow(&mut f.0));
        let mut p = 0;
        for x in self.pf.iter_mut().map(|x| &mut x.0) {
            p += *x as usize;
            if p > at {
                grow(x);
                break;
            }
        }
        let mut p = 0;
        for x in self.cf.iter_mut().map(|x| &mut x.0) {
            p += *x as usize;
            if p > at {
                grow(x);
                break;
            }
        }
        let mut p = 0;
        for x in self.languages.iter_mut().map(|x| &mut x.0) {
            p += *x as usize;
            if p > at {
                grow(x);
                break;
            }
        }
    }
}

/// Characters that a footer of the master may have, and runs and properties: each slide gets a copy.
const MAX_FOOTER: (usize, usize) = (2000, 300);

fn is_short(s: &Shape) -> bool {
    let (chars, more) = s.text.as_ref().map_or((0, 0), |t| (t.chars.len(), t.pf.len() + t.cf.len() + t.fields.len() + t.links.len() + t.numbers.len() + t.languages.len()));
    s.table.is_none() && chars <= MAX_FOOTER.0 && more + s.art.count() <= MAX_FOOTER.1
}

/// The date, footer and slide number of the master that a slide shows, with its texts: one of each.
pub(super) fn footers<'a>(said: &[u8], master: &[Shape<'a>], own: &[Shape]) -> Vec<Shape<'a>> {
    let flags = child(said, 0x0FDA).map_or(0, |a| u16_(a, 2));
    let text = |n: u16| children(said).find(|r| r.1 == 0x0FBA && r.0 == n).map(|r| r.2.chunks_exact(2).take(1000).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<u16>>());
    let wanted = [(7u8, flags & 1 != 0), (9, flags & 0x20 != 0), (8, flags & 8 != 0)];
    let mut v = vec![];
    for s in master {
        if !wanted.iter().any(|w| s.placeholder == Some(w.0) && w.1) || own.iter().chain(&v).any(|o| o.placeholder == s.placeholder) || !is_short(s) {
            continue;
        }
        let mut s = s.clone();
        if let Some(t) = &mut s.text {
            if flags & 2 != 0 && flags & 4 == 0 {
                // Today's, as a field.
                t.fields.iter_mut().filter(|f| f.1 == DATE).for_each(|f| f.1 = "datetime");
            }
            t.write(DATE, text(0).as_deref());
            t.write(FOOTER, text(2).as_deref());
        }
        v.push(s);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ppt::Cf;

    fn le(v: &[u32]) -> Vec<u8> {
        v.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    #[test]
    fn numbered_paragraphs() {
        let one = |scheme: u16, first: u16| [&le(&[0x300_0000])[..], &1u16.to_le_bytes(), &scheme.to_le_bytes(), &first.to_le_bytes(), &le(&[0, 0])].concat();
        let d = [one(3, 1), le(&[0, 0, 0]), one(9, 4)].concat();
        let e = style(&d);
        assert_eq!(e, [Some((3, 1)), None, Some((9, 4))]);
        assert!(style(&d[..d.len() - 3]).len() >= 2 && style(&[0xFF; 60]).len() < 10);
        let run = |n, extra| (n, Cf { extra, ..Default::default() });
        let mut t = Text { cf: vec![run(5, Some(0)), run(4, Some(2)), run(3, None)], ..Default::default() };
        t.number(&e);
        assert_eq!([0, 4, 5, 9].map(|i| t.number_at(i)), [Some((3, 1)), Some((3, 1)), Some((9, 4)), None]);
        // The seventeenth starts again from zero.
        let mut t = Text { cf: (0..18).map(|k| run(1, Some(k % 16))).collect(), ..Default::default() };
        t.number(&(0..18).map(|k| Some((k, 1))).collect::<Vec<_>>());
        assert_eq!(t.number_at(17), Some((17, 1)));
    }

    #[test]
    fn language_spans() {
        // Three letters in English with their spelling checked, one with only a direction, the rest in French.
        let d = [&le(&[3, 3])[..], &[1, 0, 9, 4], &le(&[1, 0x40])[..], &[1, 0], &le(&[2, 2])[..], &[12, 4]].concat();
        assert_eq!(languages(&d), [(3, Some("en-US")), (1, None), (2, Some("fr-FR"))]);
        assert_eq!(languages(&d[..d.len() - 1]).len(), 2);
        assert!(languages(&[0xFF; 40]).len() < 2);
    }

    #[test]
    fn rulers() {
        let d = [&le(&[1 << 3 | 1 << 8 | 1 << 4 | 5])[..], &[64, 2, 1, 0, 9, 9, 0, 0], &[10, 0, 20, 0, 30, 0]].concat();
        assert_eq!(ruler(&d)[..3], [(Some(10), Some(20)), (Some(30), None), (None, None)]);
        ruler(&d[..7]);
    }

    #[test]
    fn footers_of_the_master() {
        let rec = |head: u16, kind: u16, d: &[u8]| [&head.to_le_bytes()[..], &kind.to_le_bytes(), &(d.len() as u32).to_le_bytes(), d].concat();
        let said = [rec(0, 0x0FDA, &[0, 0, 0x25, 0]), rec(0x20, 0x0FBA, b"H\0i\0")].concat();
        let shape = |placeholder, field| Shape { placeholder: Some(placeholder), text: Some(Text { chars: vec![42], cf: vec![(2, Cf::default())], fields: vec![(0, field)], ..Default::default() }), ..Default::default() };
        let master = [shape(1, DATE), shape(7, DATE), shape(8, "slidenum"), shape(9, FOOTER)];
        let v = footers(&said, &master, &[]);
        assert_eq!(v.iter().map(|s| s.placeholder.unwrap()).collect::<Vec<_>>(), [7, 9]);
        let t = v[1].text.as_ref().unwrap();
        assert_eq!((String::from_utf16_lossy(&t.chars), t.cf[0].0, t.fields.len()), ("Hi".into(), 3, 0));
        assert_eq!(footers(&said, &master, &[shape(9, FOOTER)]).len(), 1);
        // Each slide has its copy: only one of each, and none that is not a footer but a book.
        let many: Vec<Shape> = (0..50).map(|_| shape(9, FOOTER)).collect();
        assert_eq!(footers(&said, &many, &[]).len(), 1);
        let mut long = shape(9, FOOTER);
        long.text.as_mut().unwrap().chars = vec![42; MAX_FOOTER.0 + 1];
        assert!(footers(&said, &[long], &[]).is_empty());
    }
}

//! Which stretches of the text have a format.
use super::*;
use search::{covers, join, Format, Letters};

/// The stretches of a paragraph with that format, in positions of its logical text.
fn stretches(p: &Paragraph, f: &Format) -> Vec<(u32, u32)> {
    let mut v = vec![];
    if f.style.as_ref().is_some_and(|s| *s != p.prop.style) {
        return v;
    }
    let mut at = 0;
    for t in &p.chunks {
        let n = if let RunContent::Text(s) = &t.content { s.len() as u32 } else { 1 };
        let c = &t.prop;
        if f.fits(&Letters { font: &c.font, size: c.size, bold: c.bold, italic: c.italic, underline: c.underline.is_some(), strike: c.strike || c.double_strike, color: c.color }) {
            join(&mut v, at, at + n);
        }
        at += n;
    }
    v
}
/// The look replaced text gets: that of the letters, and the style of their paragraph.
#[derive(Default)]
pub(super) struct Look {
    letters: Vec<CharFormat>,
    style: Option<String>,
}
impl Look {
    pub(super) fn is_empty(&self) -> bool {
        self.letters.is_empty() && self.style.is_none()
    }
}
impl Editor {
    /// The stretches of each paragraph of the document with that format.
    pub fn format_ranges(&self, f: &Format) -> HashMap<u32, Vec<(u32, u32)>> {
        let mut m = HashMap::new();
        all_paragraphs(&self.doc, &mut |p| {
            let v = stretches(p, f);
            if !v.is_empty() {
                m.insert(p.id, v);
            }
        });
        m
    }
    /// How the text at the start of a selection looks, to look for all that is like it: its letters and
    /// the style of its paragraph.
    pub fn format_like(&self, sel: Selection) -> Option<Format> {
        let p = self.paragraph(sel.0.p)?;
        let mut f = Format { style: Some(p.prop.style.clone()), ..Default::default() };
        let mut at = 0;
        let mut look = None;
        for t in &p.chunks {
            let RunContent::Text(s) = &t.content else {
                at += 1;
                continue;
            };
            // The cursor after a letter writes like it.
            if look.is_none() || at < sel.0.i || at == sel.0.i && sel.0 != sel.1 {
                look = Some(&t.prop);
            }
            at += s.len() as u32;
        }
        if let Some(c) = look {
            f.font = Some(c.font.to_string());
            f.size = Some(c.size);
            (f.bold, f.italic) = (Some(c.bold), Some(c.italic));
            (f.underline, f.strike) = (Some(c.underline.is_some()), Some(c.strike || c.double_strike));
            f.color = Some(c.color.unwrap_or(0));
        }
        Some(f)
    }
    /// With nothing written to look for, every stretch with the format: to be left as it is, or
    /// replaced. A picture or a field is not text to replace.
    pub(super) fn whole_stretches(&self, p: u32, t: &str, by: &str) -> Vec<(usize, usize, String)> {
        if self.format.empty() {
            return vec![];
        }
        let v = self.paragraph(p).map(|p| stretches(p, &self.format)).unwrap_or_default();
        let v = v.into_iter().map(|(a, b)| (a as usize, b as usize, by.to_string()));
        v.filter(|x| by.is_empty() || t.get(x.0..x.1).is_some_and(|t| !t.contains(['\u{fffc}', '\u{1}']))).collect()
    }
    /// What `new_format` changes; none if it asks for nothing.
    pub(super) fn new_look(&mut self) -> R<Look> {
        let f = self.new_format.clone();
        let mut v = vec![];
        v.extend(f.font.map(CharFormat::Font));
        v.extend(f.size.map(CharFormat::Size));
        v.extend(f.bold.map(CharFormat::Bold));
        v.extend(f.italic.map(CharFormat::Italic));
        v.extend(f.underline.map(CharFormat::Underline));
        v.extend(f.strike.map(CharFormat::Strike));
        v.extend(f.color.map(|c| CharFormat::Color(Some(c))));
        let style = f.style.map(|s| self.style_id(&s)).transpose()?;
        Ok(Look { letters: v, style })
    }
    /// Gives some stretches of a paragraph, in order, the new look.
    pub(super) fn put_look(&mut self, x: &mut Elem, f: &mut Vec<Font>, places: &[(usize, usize, String)], look: &Look) {
        if let Some(s) = look.style.as_ref().filter(|s| x.child("pPr").and_then(|p| p.child("pStyle")).and_then(|k| k.attr("val")).as_ref() != Some(*s)) {
            self.put_style(x, s);
        }
        if look.letters.is_empty() {
            return;
        }
        for (a, b, _) in places {
            isolate(&mut self.tree, x, f, *a as u32);
            isolate(&mut self.tree, x, f, *b as u32);
        }
        let records = if self.doc.track_changes { self.not_own(x) } else { HashSet::new() };
        let homes = many::Homes::of(x);
        let mut done = HashSet::new();
        let mut k = 0;
        for (begin, g) in runs(f) {
            while places.get(k).is_some_and(|q| q.1 as u32 <= begin) {
                k += 1;
            }
            let Some(q) = places.get(k) else { break };
            if g.id == 0 || begin < q.0 as u32 || begin + g.len > q.1 as u32 {
                continue;
            }
            let run = homes.runs_of(&Font { text: true, ..g });
            let Some(r) = run.first().and_then(|r| homes.find_mut(x, *r)).filter(|r| done.insert(r.id)) else { continue };
            self.rpr(r, &[]);
            let id = r.id;
            if let Some(k) = r.child_mut("rPr") {
                let old = records.contains(&id).then(|| k.clone());
                self.character(k, &look.letters);
                if let Some(old) = old {
                    self.note_format(k, old);
                }
            }
        }
    }
    /// The paragraph style wins: out with whatever was covering it.
    pub(super) fn put_style(&mut self, x: &mut Elem, style: &str) {
        let tracks = self.doc.track_changes;
        // How tall a drop cap is comes from its lines.
        let cap = super::lists::is_drop_cap(x);
        let records = if tracks { self.not_own(x) } else { HashSet::new() };
        let old = if tracks && !self.is_new(x) { Some(x.child("pPr").cloned().unwrap_or_else(|| self.e("pPr", &[]))) } else { None };
        if x.child("pPr").is_none() {
            let q = self.e("pPr", &[]);
            x.children.insert(0, Child::E(q));
        }
        let k = self.e("pStyle", &[("val", style)]);
        if let Some(q) = x.child_mut("pPr") {
            for n in ["pStyle", "ind", "jc", "outlineLvl"].iter().chain(if cap { &[][..] } else { &["numPr", "spacing"] }) {
                q.remove(n);
            }
            // The mark can be a change, that is not format.
            if let Some(r) = q.child_mut("rPr") {
                r.children.retain(|h| matches!(h, Child::E(m) if changes::is_rev(m)));
                if r.children.is_empty() {
                    q.remove("rPr");
                }
            }
            insert(q, k, PPR_ORDER);
            if let Some(old) = old {
                self.note_format(q, old);
            }
        }
        for r in x.elems_mut().filter(|r| r.is("r")) {
            let id = r.id;
            if let Some(k) = r.child_mut("rPr") {
                let old = records.contains(&id).then(|| k.clone());
                for n in ["rFonts", "color", "b", "bCs"].iter().chain(if cap { &[][..] } else { &["sz", "szCs"] }) {
                    k.remove(n);
                }
                if let Some(old) = old {
                    self.note_format(k, old);
                }
            }
        }
    }
    /// Leaves only the places to replace that have the format being looked for.
    pub(super) fn keep_format(&self, p: u32, v: &mut Vec<(usize, usize, String)>) {
        if self.format.empty() {
            return;
        }
        let ok = self.paragraph(p).map(|p| stretches(p, &self.format)).unwrap_or_default();
        v.retain(|x| covers(&ok, x.0 as u32, x.1 as u32));
    }
    /// The stretches of each paragraph that some selections take, to look only there. What reaches
    /// the end of a paragraph has no end: it goes on being so whatever is typed or undone.
    pub fn stretches_of(&self, v: &[Selection]) -> HashMap<u32, Vec<(u32, u32)>> {
        let mut o: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
        for (p, parts) in v.iter().flat_map(|s| self.pieces(*s)) {
            let n = self.len(p);
            o.entry(p).or_default().extend(parts.iter().map(|x| (x.0, if x.1 >= n { u32::MAX } else { x.1 })).filter(|x| x.0 < x.1.min(n)));
        }
        o
    }
    /// To replace in everything, whatever stretches are chosen; [`Editor::put_within`] gives them back.
    pub fn take_within(&mut self) -> Option<Within> {
        self.within.take()
    }
    pub fn put_within(&mut self, w: Option<Within>) {
        self.within = w;
    }
    /// Only what is inside `within`; a stretch looked for by its format alone is cut to it.
    pub(super) fn keep_within(&self, p: u32, t: &str, v: &mut Vec<(usize, usize, String)>, by_format: bool) {
        let Some(w) = &self.within else { return };
        let w = w.places.get(&p).map_or(&[][..], |w| w);
        if !by_format {
            return v.retain(|x| covers(w, x.0 as u32, x.1 as u32));
        }
        // Whole letters, whatever the ends say.
        let whole = |mut i: usize| {
            i = i.min(t.len());
            while !t.is_char_boundary(i) {
                i -= 1;
            }
            i
        };
        *v = v.iter().flat_map(|x| w.iter().map(|w| (whole(x.0.max(w.0 as usize)), whole(x.1.min(w.1 as usize)), x.2.clone()))).filter(|x| x.0 < x.1).collect();
    }
    /// What is replaced makes longer or shorter the stretches it is in: where each one ended, and
    /// by how much.
    pub(super) fn move_within(&mut self, p: u32, v: &[(u32, i64)]) {
        let Some(Within { places, moved, .. }) = &mut self.within else { return };
        let Some(w) = places.get_mut(&p) else { return };
        let before = w.clone();
        for at in w.iter_mut().flat_map(|x| [&mut x.0, &mut x.1]).filter(|x| **x != u32::MAX) {
            let d: i64 = v.iter().filter(|x| x.0 <= *at).map(|x| x.1).sum();
            *at = (*at as i64 + d).clamp(0, u32::MAX as i64 - 1) as u32;
        }
        moved.push((p, before, w.clone()));
    }
    /// In a paragraph that a replacement has made, it is looked for in these stretches.
    pub(super) fn set_within(&mut self, p: u32, v: Vec<(u32, u32)>) {
        let Some(w) = &mut self.within else { return };
        w.texts.entry(p).or_default();
        let before = w.places.insert(p, v.clone()).unwrap_or_default();
        if before != v || v.iter().any(|x| x.1 != u32::MAX) {
            w.moved.push((p, before, v));
        }
    }
    /// From now on it is looked for only in these selections. Says if there is anything in them.
    pub fn look_within(&mut self, v: &[Selection]) -> bool {
        let places = self.stretches_of(v);
        // All of them at once: one by one, each is looked for from the start of the document.
        let shown = self.shown();
        let texts = places.keys().map(|p| (*p, shown.get(p).map_or_else(|| self.logical(*p), |q| q.logical()))).collect();
        self.within = places.values().any(|v| !v.is_empty()).then_some(Within { places, texts, moved: vec![] });
        self.within.is_some()
    }
    pub fn look_everywhere(&mut self) {
        self.within = None;
    }
    /// The stretches of each paragraph where it is looked for, if it is not everywhere.
    pub fn within(&self) -> Option<&HashMap<u32, Vec<(u32, u32)>>> {
        self.within.as_ref().map(|w| &w.places)
    }
    /// The replacement in course did not come to anything.
    pub(super) fn forget_moved(&mut self) {
        let Some(w) = &mut self.within else { return };
        while let Some((p, before, _)) = w.moved.pop() {
            w.places.insert(p, before);
        }
    }
    /// After any change, the stretches go on being of the same text. `known` says where they are
    /// now in the paragraphs that were replaced or are undone. Returns those a replacement moved.
    pub(super) fn follow_within(&mut self, known: Vec<Moved>) -> Vec<Moved> {
        let Some(mut w) = self.within.take() else { return vec![] };
        let moved = std::mem::take(&mut w.moved);
        // All of them at once: one by one, each is looked for from the start of the document.
        let shown = self.shown();
        for (p, old) in &mut w.texts {
            let Some(q) = shown.get(p) else { continue };
            let now = q.logical();
            if now == *old {
                continue;
            }
            if let Some(v) = w.places.get_mut(p).filter(|_| !moved.iter().any(|m| m.0 == *p)) {
                let mut placed = false;
                for m in known.iter().filter(|m| m.0 == *p) {
                    if m.1 == *v {
                        (*v, placed) = (m.2.clone(), true);
                    }
                }
                if !placed {
                    follow(old, &now, v);
                }
            }
            *old = now;
        }
        self.within = Some(w);
        moved
    }
}

/// Where it is looked for, when it is not everywhere.
pub struct Within {
    places: HashMap<u32, Vec<(u32, u32)>>,
    /// The text those places are of.
    texts: HashMap<u32, String>,
    /// What the replacement in course has moved.
    moved: Vec<Moved>,
}
/// A paragraph, and the stretches in it before and after a replacement.
pub(super) type Moved = (u32, Vec<(u32, u32)>, Vec<(u32, u32)>);

/// Moves the ends of some stretches from a text to the one it is now, which differs in one place.
fn follow(old: &str, now: &str, v: &mut [(u32, u32)]) {
    let same = |a: &mut dyn Iterator<Item = (u8, u8)>| a.take_while(|x| x.0 == x.1).count();
    let mut a = same(&mut old.bytes().zip(now.bytes()));
    while !old.is_char_boundary(a) || !now.is_char_boundary(a) {
        a -= 1;
    }
    let mut z = same(&mut old.as_bytes()[a..].iter().rev().copied().zip(now.as_bytes()[a..].iter().rev().copied()));
    while !old.is_char_boundary(old.len() - z) || !now.is_char_boundary(now.len() - z) {
        z -= 1;
    }
    let (end, grown) = ((old.len() - z) as u32, now.len() as i64 - old.len() as i64);
    let a = a as u32;
    for x in v {
        for (at, last) in [(&mut x.0, false), (&mut x.1, true)] {
            if *at == u32::MAX || *at <= a {
                continue;
            }
            // Inside what changed: at the start of it, or at its end.
            *at = if *at >= end || last { ((*at).max(end) as i64 + grown) as u32 } else { a };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_and_replaces_by_format() {
        let mut e = Editor::blank();
        let s = e.start();
        let (_, s) = e.write((s, s), "gato ", &[]).unwrap();
        let (_, s) = e.write((s, s), "gato", &[CharFormat::Bold(true)]).unwrap();
        e.write((s, s), " gato", &[CharFormat::Bold(false)]).unwrap();
        let bold = Format { bold: Some(true), ..Default::default() };
        let p = e.start().p;
        assert_eq!(e.format_ranges(&bold).get(&p), Some(&vec![(5, 9)]));
        assert!(e.format_ranges(&Format { style: Some("Otro".into()), ..Default::default() }).is_empty());
        e.format = bold;
        let s = e.start();
        let (n, _) = e.replace("gato", "perro", None, (s, s)).unwrap();
        assert_eq!((n, e.logical(p).as_str()), (1, "gato perro gato"));
    }
    #[test]
    fn only_in_the_selection() {
        let mut e = Editor::blank();
        let mut s = (e.start(), e.start());
        for (i, t) in ["gato gato gato", "gato", "gato"].iter().enumerate() {
            s = if i > 0 { e.split(s).unwrap() } else { s };
            s = e.write(s, t, &[]).unwrap();
        }
        let z = s.1;
        let a = e.start();
        // From the second one of the first paragraph to the whole second one.
        let second = *e.order.keys().find(|p| **p != a.p && **p != z.p && e.logical(**p) == "gato").unwrap();
        let w = e.stretches_of(&[(TextPos { p: a.p, i: 5 }, TextPos { p: second, i: 4 })]);
        assert_eq!((w.len(), &w[&a.p]), (2, &vec![(5, u32::MAX)]));
        // A piece in the middle follows what grows inside it and before it.
        assert!(e.look_within(&[(TextPos { p: a.p, i: 5 }, TextPos { p: a.p, i: 9 })]));
        for (by, n, t) in [("un perro", 1, "gato un perro gato"), ("x", 0, "gato un perro gato")] {
            assert_eq!(e.replace("gato", by, None, (a, a)).unwrap().0, n);
            assert_eq!(e.logical(a.p), t);
            assert_eq!(e.within().unwrap()[&a.p], [(5, 13)]);
        }
        {
            e.undo(false);
            assert_eq!((e.logical(a.p).as_str(), e.within().unwrap()[&a.p][0]), ("gato gato gato", (5, 9)));
            e.undo(true);
            assert_eq!(e.within().unwrap()[&a.p], [(5, 13)]);
        }
        // Typed before it and inside it.
        let at = |i| (TextPos { p: a.p, i }, TextPos { p: a.p, i });
        e.write(at(0), "ñu ", &[]).unwrap();
        e.write(at(10), "ñ", &[]).unwrap();
        assert_eq!(e.within().unwrap()[&a.p], [(9, 19)]);
        while e.logical(a.p) != "gato gato gato" {
            e.undo(false);
        }
        assert_eq!(e.within().unwrap()[&a.p], [(5, 9)]);
        e.replace("gato", "un perro", None, (a, a)).unwrap();
        e.look_within(&[(TextPos { p: a.p, i: 5 }, TextPos { p: second, i: 4 })]);
        assert_eq!(e.within().unwrap(), &w);
        assert_eq!(e.replace("gato", "pez", None, (a, a)).unwrap().0, 2);
        assert_eq!((e.logical(a.p), e.logical(second), e.logical(z.p)), ("gato un perro pez".into(), "pez".into(), "gato".into()));
    }
    /// Found in a review: undoing left the stretch in the middle of a letter, and the program closed.
    #[test]
    fn stretches_go_back_with_what_is_undone() {
        for track in [false, true] {
            let mut e = Editor::blank();
            let s = e.start();
            let (_, s) = e.write((s, s), "hola ", &[]).unwrap();
            e.write((s, s), "ñandú azul marino", &[CharFormat::Bold(true)]).unwrap();
            let p = e.start().p;
            e.doc.track_changes = track;
            let place = |i| TextPos { p, i };
            assert!(e.look_within(&[(place(0), place(12))]));
            e.format = Format { bold: Some(true), ..Default::default() };
            let before = e.logical(p);
            for by in ["X", "ñññññññññ", "X"] {
                assert_eq!(e.replace("", by, None, (place(0), place(0))).unwrap().0, 1);
                let end = if track { 12 } else { 5 } + by.len() as u32;
                assert_eq!((e.logical(p).contains(by), e.within().unwrap()[&p][0]), (true, (0, end)), "{by} {track}");
                e.undo(false);
                assert_eq!((e.logical(p), e.within().unwrap()[&p][0]), (before.clone(), (0, 12)));
            }
            // Ends that are not of a whole letter do nothing wrong.
            e.within.as_mut().unwrap().places.insert(p, vec![(6, 11)]);
            e.replace("", "é", None, (place(0), place(0))).unwrap();
            assert!(e.logical(p).contains('é'));
        }
    }
    /// Looking in what is selected, each key costs a bit more, not once more for each paragraph.
    #[test]
    fn typing_while_it_looks_in_a_long_selection_is_quick() {
        let time = |n: usize| {
            let mut e = Editor::blank();
            let s = e.start();
            e.paste_text((s, s), &"una línea de texto\n".repeat(n)).unwrap();
            let all = (e.start(), e.final_());
            // The best of three: on a busy machine one of them may take twice as long.
            let keys = |e: &mut Editor| {
                let once = |e: &mut Editor| {
                    let t = testdir::CpuTimer::start();
                    for _ in 0..5 {
                        e.write((e.start(), e.start()), "a", &[]).unwrap();
                    }
                    t.elapsed().as_secs_f64()
                };
                (0..3).map(|_| once(e)).fold(f64::MAX, f64::min)
            };
            let plain = keys(&mut e);
            assert!(e.look_within(&[all]));
            assert_eq!(e.within().unwrap().len(), n + 1);
            (plain, keys(&mut e))
        };
        let (plain, looking) = time(24_000);
        // It took fifteen times as much.
        assert!(looking < plain * 4., "{plain} {looking}");
    }
    /// With the changes tracked, what is struck out is still in the text.
    #[test]
    fn stretches_follow_tracked_replacements() {
        let mut e = Editor::blank();
        let s = e.start();
        e.write((s, s), "gato gato gato gato", &[]).unwrap();
        e.doc.track_changes = true;
        let p = e.start().p;
        let place = |i| TextPos { p, i };
        assert!(e.look_within(&[(place(0), place(14))]));
        assert_eq!(e.replace("gato", "x", None, (place(0), place(0))).unwrap().0, 3);
        assert_eq!((e.logical(p).as_str(), e.within().unwrap()[&p][0]), ("gatox gatox gatox gato", (0, 17)));
        e.undo(false);
        assert_eq!(e.within().unwrap()[&p][0], (0, 14));
        assert_eq!(e.replace("gato", "", None, (place(0), place(0))).unwrap().0, 3);
        assert_eq!(e.within().unwrap()[&p][0], (0, 14));
    }
    #[test]
    fn text_like_the_one_here() {
        let mut e = Editor::blank();
        let s = e.start();
        e.write((s, s), "un gato y otro gato", &[]).unwrap();
        let p = e.start().p;
        let at = |i| TextPos { p, i };
        for (a, b) in [(3, 7), (15, 19)] {
            e.format_value((at(a), at(b)), &[CharFormat::Bold(true)]).unwrap();
        }
        // Chosen, or with the cursor after one of its letters.
        for s in [(at(3), at(7)), (at(5), at(5)), (at(7), at(7))] {
            let f = e.format_like(s).unwrap();
            assert_eq!(e.format_ranges(&f)[&p], [(3, 7), (15, 19)], "{s:?}");
        }
        let f = e.format_like((at(7), at(9))).unwrap();
        assert_eq!(e.format_ranges(&f)[&p], [(0, 3), (7, 15)]);
    }
    #[test]
    fn replaces_the_look() {
        let mut e = Editor::blank();
        let s = e.start();
        e.write((s, s), "un gato y otro gato", &[]).unwrap();
        let s = (e.start(), e.start());
        let p = s.0.p;
        let bold = Format { bold: Some(true), ..Default::default() };
        // Only the look, everywhere; then only one.
        e.new_format = Format { color: Some(0xC00000), size: Some(20.), ..bold.clone() };
        assert_eq!(e.replace("gato", "", None, s).unwrap().0, 2);
        assert_eq!(e.logical(p), "un gato y otro gato");
        assert_eq!(e.format_ranges(&e.new_format.clone())[&p], [(3, 7), (15, 19)]);
        e.new_format = Format { italic: Some(true), ..Default::default() };
        let (n, z) = e.replace("gato", "", Some(TextPos { p, i: 15 }), s).unwrap();
        assert_eq!((n, z.1.i), (1, 19));
        assert_eq!(e.format_ranges(&e.new_format.clone())[&p], [(15, 19)]);
        // Nothing written to look for: what is bold, and its text too.
        e.format = Format { italic: Some(false), ..bold.clone() };
        e.new_format = Format { bold: Some(false), ..Default::default() };
        assert_eq!(e.replace("", "perro", None, s).unwrap().0, 1);
        assert_eq!(e.logical(p), "un perro y otro gato");
        assert_eq!(e.format_ranges(&bold)[&p], [(16, 20)]);
        // A style goes to the paragraph, and all of it is one step.
        e.format = Format::default();
        e.new_format = Format { style: Some("+heading 1".into()), underline: Some(true), ..Default::default() };
        e.replace("otro", "", None, s).unwrap();
        assert!(e.paragraph(p).unwrap().prop.outline.is_some());
        e.undo(false).unwrap();
        assert!(e.paragraph(p).unwrap().prop.outline.is_none());
        // Recording changes, the new text comes with it.
        e.doc.track_changes = true;
        e.new_format = Format { italic: Some(true), ..Default::default() };
        e.replace("perro", "pez", None, s).unwrap();
        e.resolve_all_changes(s, true).unwrap();
        assert_eq!((e.logical(p).as_str(), &e.format_ranges(&e.new_format.clone())[&p][..]), ("un pez y otro gato", &[(3, 6), (14, 18)][..]));
    }
}

//! From a paragraph to lines.
use crate::bidi_line::MARKER;
use crate::letters::shaped;
use crate::pages::Engine;
use crate::{author_color, caps, DrawList, PageLink, Balloon, SourcePos, PageText, After};
use render::{Face, Shape, Command, Dash};
use document::*;
use std::sync::Arc;

/// Where the bar of a changed line goes, from the edge of the text.
pub(crate) const BAR: f32 = -10.;

#[derive(Clone, Debug)]
pub(crate) enum Kind {
    Text(Arc<Shape>),
    Space(Arc<Shape>),
    Tab,
    Object(Arc<Object>),
    Equation(Arc<equations::Drawn>),
    /// Text turned a quarter.
    Turned(Arc<crate::letters::Turned>),
    LineBreak,
    PageBreak,
    ColumnBreak,
    /// No size: it only carries the note or the floating object.
    Anchor,
    /// The hyphen of a word split by hyphenation: drawn only if it ends the line. With `true` it
    /// is a soft hyphen of the text (U+00AD), which takes its place for the cursor.
    Hyphen(Arc<Shape>, bool),
}
#[derive(Clone, Debug)]
pub(crate) struct Atom {
    pub kind: Kind,
    pub width: f32,
    /// The line can be broken after it.
    pub cut: bool,
    pub prop: Arc<PropC>,
    pub face: Arc<Face>,
    pub size: f32,
    pub rise: f32,
    pub note: Option<usize>,
    /// Offset when drawing (list markers to the right).
    pub offset: f32,
    pub source: SourcePos,
    /// Embedding level of Unicode's bidirectional algorithm: odd, right to left.
    pub level: u8,
}
/// The text of a paragraph with the codes of its fields in place of what they show, and where each
/// piece begins and, if it is a code, ends.
#[allow(clippy::type_complexity)]
fn with_codes(p: &Paragraph, codes: &[Code]) -> (Vec<Run>, Vec<(u32, Option<u32>)>) {
    let (mut v, mut places) = (vec![], vec![]);
    let mut left = codes.iter().peekable();
    let mut add = |prop: &Arc<PropC>, content, from, until| {
        v.push(Run { prop: prop.clone(), content });
        places.push((from, until));
    };
    let (mut pos, mut hidden) = (0, 0);
    for t in &p.chunks {
        let (mut a, end) = (pos, pos + t.content.len() as u32);
        let start = pos;
        pos = end;
        loop {
            while let Some(c) = left.next_if(|c| c.from <= a && (c.from < end || c.from == c.until)) {
                add(&t.prop, RunContent::Text(c.text.to_string()), c.from, Some(c.until));
                hidden = c.until.max(hidden);
            }
            a = a.max(hidden);
            if a >= end {
                if start == end && a <= end {
                    add(&t.prop, t.content.clone(), a, None);
                }
                break;
            }
            let until = left.peek().map_or(end, |c| c.from.min(end));
            match &t.content {
                RunContent::Text(s) => add(&t.prop, RunContent::Text(s.get((a - start) as usize..(until - start) as usize).unwrap_or("").into()), a, None),
                x => add(&t.prop, x.clone(), a, None),
            }
            a = until;
            if a >= end {
                break;
            }
        }
    }
    for c in left {
        add(&p.end, RunContent::Text(c.text.to_string()), c.from, Some(c.until));
    }
    (v, places)
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Break {
    Page,
    Column,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct Line {
    pub height: f32,
    pub d: DrawList,
    pub notes: Vec<usize>,
    pub brk: Option<Break>,
    /// With their link and where they are in the text.
    pub floats: Vec<(Arc<Object>, Arc<PropC>, SourcePos)>,
    /// Baseline, from the top of the line.
    pub base: f32,
    /// What a line spacing of more than one adds under the text: the last line of a page does not
    /// need it.
    pub lead: f32,
}

pub fn letter_space(f: &Arc<Shape>, e: f32) -> Arc<Shape> {
    if e == 0. { f.clone() } else { Arc::new(f.dressed(f.look, e)) }
}
/// Where the number of a note is in its text: at the start, or after some signs.
fn place_of_mark(s: &str, mark: &str) -> Option<usize> {
    let at = s.find(|c: char| c.is_alphanumeric() || mark.starts_with(c)).filter(|_| !mark.is_empty())?;
    s[at..].starts_with(mark).then_some(at)
}
/// With the space between letters of `c` and their look; almost always there is nothing to do.
pub(crate) fn spaced(f: Arc<Shape>, c: &PropC, size: f32) -> Arc<Shape> {
    if c.char_spacing == 0. && c.fx == LetterFx::default() {
        return f;
    }
    Arc::new(f.dressed(look_of(c.fx), c.char_spacing / size))
}
/// A word or a space, before it has a place.
#[allow(clippy::too_many_arguments)]
#[inline]
fn piece(f: Arc<Shape>, es: bool, cut: bool, prop: &Arc<PropC>, face: &Arc<Face>, size: f32, rise: f32, source: SourcePos, level: u8) -> Atom {
    Atom {
        width: f.width * size,
        kind: if es { Kind::Space(f) } else { Kind::Text(f) },
        cut,
        prop: prop.clone(),
        face: face.clone(),
        size,
        rise,
        note: None,
        offset: 0.,
        source,
        level,
    }
}
/// How letters with those effects are drawn.
pub fn look_of(c: LetterFx) -> render::LetterLook {
    render::LetterLook { stretch: c.stretch as f32 / 100., outline: c.outline, rim: None, shadow: c.shadow, relief: c.relief, opacity: c.opacity }
}

/// A wavy line. The waves go by the position on the line, so they follow on from one word to the next.
pub fn wave(o: &mut Vec<Command>, x: f32, y: f32, w: f32, thickness: f32, color: u32) {
    let step = (thickness * 2.5).max(1.5);
    // A line of the page at most.
    let (mut a, end, mut k) = (x, x + w.min(4000.), (x / step) as i32);
    while a < end {
        let b = ((k + 1) as f32 * step).max(a + step * 0.05).min(end);
        let height = |v: f32| {
            let p = (v / step).rem_euclid(2.);
            y + thickness * if p < 1. { p } else { 2. - p } * 1.4
        };
        o.push(Command::Line { x0: a, y0: height(a), x1: b, y1: height(b), thickness: thickness * 0.8, color, dash: Dash::Solid });
        (a, k) = (b, k + 1);
    }
}

fn ideograph(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFF60 | 0x20000..=0x3FFFF)
}

/// The words and the spaces of a text: where each one begins and ends, whether it is of spaces and
/// whether the line can be broken after it.
fn pieces(s: &str, chunks: &mut Vec<(usize, usize, bool, bool)>) {
    let mut begin = 0;
    let b = s.as_bytes();
    let (mut i, mut spacing) = (0, None);
    loop {
        // Inside of a word, a letter of ASCII before another one changes nothing.
        while spacing == Some(false) && i + 1 < b.len() && b[i].is_ascii() && b[i + 1].is_ascii() && !matches!(b[i], b' ' | b'-') && i + 1 - begin <= 4000 {
            i += 1;
        }
        let Some(c) = s[i..].chars().next() else { break };
        let end = i + c.len_utf8();
        let es = c == ' ' || c == '\u{2003}' || c == '\u{2002}' || c == '\u{3000}';
        if spacing.is_some_and(|e| e != es) && i > begin {
            chunks.push((begin, i, spacing == Some(true), spacing == Some(true)));
            begin = i;
        }
        spacing = Some(es);
        let next = s[end..].chars().next();
        let dash = matches!(c, '-' | '–' | '—') && i > begin && next.is_some_and(|x| x.is_alphabetic());
        if !es && (dash || ideograph(c) || next.is_some_and(ideograph) || c == '\u{200b}') || end - begin > 4000 {
            chunks.push((begin, end, es, true));
            begin = end;
            spacing = None;
        }
        i = end;
    }
    if begin < s.len() {
        chunks.push((begin, s.len(), spacing == Some(true), spacing == Some(true)));
    }
}

impl Engine<'_> {
    pub(crate) fn face_of(&mut self, c: &PropC) -> Arc<Face> {
        self.f.find(&c.font, c.bold, c.italic)
    }

    pub(crate) fn text(&mut self, s: &str, prop: &Arc<PropC>, source: SourcePos, v: &mut Vec<Atom>) {
        if prop.fx.turn != 0 {
            return self.turned_text(s, prop, source, v);
        }
        if s.contains('\u{AD}') {
            return self.soft_hyphens(s, prop, source, v);
        }
        if self.bidi.is_some() {
            return self.text_bidi(s, prop, source, v);
        }
        self.text_level(s, prop, source, 0, v)
    }

    /// `text` at one embedding level.
    pub(crate) fn text_level(&mut self, s: &str, prop: &Arc<PropC>, source: SourcePos, level: u8, v: &mut Vec<Atom>) {
        let face = self.face_of(prop);
        let mut size = prop.size;
        let mut rise = prop.raise;
        if prop.position != 0 {
            rise += size * if prop.position > 0 { 0.34 } else { -0.14 };
            size *= 0.65;
        }
        let shift;
        let s = if prop.caps {
            shift = caps(s);
            &shift
        } else {
            s
        };
        let mut chunks = std::mem::take(&mut self.chunks);
        pieces(s, &mut chunks);
        v.reserve(chunks.len());
        // One of every two is a space, the same as the one before.
        let mut space: Option<Arc<Shape>> = None;
        for (a, b, es, cut) in chunks.drain(..) {
            let t = &s[a..b];
            if prop.small_caps && !es && t.chars().any(char::is_lowercase) {
                // Lower case as small capitals.
                let mut k = 0;
                while k < t.len() {
                    let min = t[k..].chars().next().is_some_and(char::is_lowercase);
                    let n = t[k..].char_indices().find(|(_, c)| c.is_lowercase() != min).map_or(t.len() - k, |x| x.0);
                    let u = caps(&t[k..k + n]);
                    let s = SourcePos { begin: source.begin + if source.fixed { 0 } else { (a + k) as u32 }, ..source };
                    k += n;
                    let tt = if min { size * 0.8 } else { size };
                    self.set_text(&u, false, cut && k >= t.len(), prop, &face, tt, rise, s, level, v);
                }
            } else {
                let s = SourcePos { begin: source.begin + if source.fixed { 0 } else { a as u32 }, ..source };
                if t != " " {
                    self.set_text(t, es, cut, prop, &face, size, rise, s, level, v);
                    continue;
                }
                let f = space.get_or_insert_with(|| spaced(shaped(self.f, &face, prop, t, level % 2 == 1), prop, size));
                v.push(piece(f.clone(), es, cut, prop, &face, size, rise, s, level));
            }
        }
        self.chunks = chunks;
    }

    #[allow(clippy::too_many_arguments)]
    fn set_text(&mut self, t: &str, es: bool, cut: bool, prop: &Arc<PropC>, face: &Arc<Face>, size: f32, rise: f32, source: SourcePos, level: u8, v: &mut Vec<Atom>) {
        let f = shaped(self.f, face, prop, t, level % 2 == 1);
        v.push(piece(spaced(f, prop, size), es, cut, prop, face, size, rise, source, level));
    }

    fn mark_of(&self, i: usize) -> String {
        self.marks.as_ref().and_then(|m| m.get(i)).or(self.doc.notes.get(i).map(|n| &n.mark)).cloned().unwrap_or_default()
    }
    pub(crate) fn atoms(&mut self, p: &Paragraph) -> Vec<Atom> {
        self.atoms_upto(p, usize::MAX).0
    }

    /// The atoms of the first `max` bytes of text of `p`, and whether they are all of them.
    pub(crate) fn atoms_upto(&mut self, p: &Paragraph, max: usize) -> (Vec<Atom>, bool) {
        let mut complete = true;
        let mut v = vec![];
        let loose = |kind, prop: &Arc<PropC>, face: Arc<Face>, cut| Atom {
            kind,
            width: 0.,
            cut,
            prop: prop.clone(),
            face,
            size: prop.size,
            rise: 0.,
            note: None,
            offset: 0.,
            source: SourcePos::default(),
            level: 0,
        };
        let outer = self.bidi.take();
        self.bidi = crate::bidi_line::paragraph_levels(p);
        if let Some(m) = &p.mark {
            let n = v.len();
            match &m.picture {
                Some(o) => {
                    let mut a = loose(Kind::Object(o.clone()), &m.prop, self.face_of(&m.prop), false);
                    (a.width, a.source) = (o.width, MARKER);
                    v.push(a);
                }
                None => self.mark_text(p, &m.text, &m.prop, &mut v),
            }
            let an: f32 = v[n..].iter().map(|a| a.width).sum();
            // Right to left, the marker stays at the start.
            let k = match m.align {
                _ if p.prop.rtl => 0.,
                Align::Right => 1.,
                Align::Center => 0.5,
                _ => 0.,
            };
            for a in &mut v[n..] {
                a.offset = -an * k;
                a.cut = false;
                if k == 1. {
                    a.offset += 0.;
                }
            }
            if k > 0. {
                // The marker is drawn towards the left: it does not take its whole width.
                if let Some(u) = v.last_mut() {
                    u.width -= an * k;
                }
            }
            let face = self.face_of(&m.prop);
            if m.tab {
                v.push(loose(Kind::Tab, &m.prop, face, false));
            } else if m.space {
                self.mark_text(p, " ", &m.prop, &mut v);
            }
        }
        // The mark at the start of a note numbered by page is not the one written there.
        let own_mark = self.note_now.take().map(|i| (self.doc.notes.get(i).map_or("", |n| &n.mark), self.mark_of(i)));
        let mut pos = 0;
        // Nearly always none.
        let codes = self.doc.codes(p.id);
        let (shown, places) = if codes.is_empty() { Default::default() } else { with_codes(p, codes) };
        // The phonetic guide of the last ones, and where they begin.
        let mut guide: Option<(&Arc<ruby::Ruby>, usize)> = None;
        for (n, t) in if codes.is_empty() { &p.chunks[..] } else { &shown[..] }.iter().enumerate() {
            if guide.is_some() || t.prop.ruby.is_some() {
                let same = ruby::Ruby::same(guide.map(|g| g.0), t.prop.ruby.as_ref());
                if let Some((r, from)) = guide.filter(|_| !same) {
                    self.guided(r, from, &mut v);
                }
                if !same {
                    guide = t.prop.ruby.as_ref().map(|r| (r, v.len()));
                }
            }
            let place = places.get(n);
            if let Some(q) = place {
                pos = q.0;
            }
            if pos as usize >= max {
                complete = false;
                break;
            }
            let deleted = t.prop.change.as_ref().is_some_and(|c| c.kind == RevisionKind::Deleted);
            // What floats is not in the text: `PageText::floats`.
            let floats = matches!(&t.content, RunContent::Object(o) if o.anchor.is_some());
            // What is deleted is not spell checked, nor what nobody wrote.
            let lang = if deleted || floats || t.prop.computed { lang::NO_PROOFING } else { t.prop.lang };
            let source = SourcePos { p: p.id, begin: pos, fixed: !matches!(t.content, RunContent::Text(_)), brk: matches!(t.content, RunContent::PageBreak | RunContent::ColumnBreak), more: 0, lang };
            if let (Some((from, Some(until))), RunContent::Text(s)) = (place, &t.content) {
                self.varies = true;
                let at = SourcePos { p: if until > from { p.id } else { 0 }, begin: *from, fixed: true, brk: false, more: (until - from).saturating_sub(1), lang: lang::NO_PROOFING };
                pos = *until;
                self.text(s, &t.prop, at, &mut v);
                continue;
            }
            pos += t.content.len() as u32;
            // As if accepted: what is deleted is not shown, but it still takes its place in the paragraph.
            if !self.doc.show_changes && deleted {
                continue;
            }
            let from = v.len();
            let face = |s: &mut Self| s.face_of(&t.prop);
            // What is struck out and takes no place in the text: the cursor does not go through it.
            let (content, source) = match &t.content {
                RunContent::Gone(x) => (&**x, SourcePos { p: 0, lang: lang::NO_PROOFING, ..Default::default() }),
                x => (x, source),
            };
            match content {
                RunContent::Text(s) if source.begin == 0 && own_mark.as_ref().is_some_and(|m| place_of_mark(s, m.0).is_some()) => {
                    let Some((old, new)) = &own_mark else { continue };
                    let at = place_of_mark(s, old).unwrap_or(0);
                    if at > 0 {
                        self.text(&s[..at], &t.prop, source, &mut v);
                    }
                    self.text(new, &t.prop, SourcePos { fixed: true, begin: at as u32, ..source }, &mut v);
                    self.text(&s[at + old.len()..], &t.prop, SourcePos { begin: (at + old.len()) as u32, ..source }, &mut v);
                }
                RunContent::Text(s) => {
                    let room = max - source.begin as usize;
                    let s = if s.len() > room {
                        complete = false;
                        &s[..s.floor_char_boundary(room)]
                    } else {
                        &s[..]
                    };
                    // Tabs and stray breaks inside the text count as spaces.
                    if s.bytes().fold(false, |any, b| any | matches!(b, b'\n' | b'\r' | b'\t')) {
                        self.text(&s.replace(['\n', '\r', '\t'], " "), &t.prop, source, &mut v)
                    } else {
                        self.text(s, &t.prop, source, &mut v)
                    }
                }
                RunContent::Tab => {
                    let c = face(self);
                    v.push(loose(Kind::Tab, &t.prop, c, true))
                }
                RunContent::LineBreak => {
                    let c = face(self);
                    v.push(loose(Kind::LineBreak, &t.prop, c, true))
                }
                RunContent::PageBreak => {
                    let c = face(self);
                    v.push(loose(Kind::PageBreak, &t.prop, c, true))
                }
                RunContent::ColumnBreak => {
                    let c = face(self);
                    v.push(loose(Kind::ColumnBreak, &t.prop, c, true))
                }
                RunContent::PageNum => {
                    self.varies = true;
                    self.says_page |= self.in_body;
                    let s = self.page_num.clone();
                    self.text(&s, &t.prop, source, &mut v)
                }
                RunContent::PageCount => {
                    self.varies = true;
                    self.uses_total |= self.in_body;
                    self.shows_total = true;
                    let s = self.total.to_string();
                    self.text(&s, &t.prop, source, &mut v)
                }
                RunContent::Note(i) => {
                    self.varies = true;
                    let mut q = (*t.prop).clone();
                    q.position = 1;
                    let n = v.len();
                    let s = self.mark_of(*i);
                    let q = Arc::new(q);
                    if s.is_empty() {
                        let c = face(self);
                        v.push(loose(Kind::Anchor, &q, c, false));
                    } else {
                        self.text(&s, &q, source, &mut v);
                    }
                    if let Some(a) = v.get_mut(n) {
                        a.note = Some(*i);
                    }
                }
                RunContent::Object(o) if matches!(o.drawing, document::Drawing::Hidden) => {}
                RunContent::Object(o) => {
                    let c = face(self);
                    let o = &self.grown(o);
                    // What floats takes no room in the line: anchored inside a word, it does not break it.
                    let cut = o.anchor.is_none() || v.last().is_none_or(|u| u.cut);
                    let mut a = loose(Kind::Object(o.clone()), &t.prop, c, cut);
                    if o.anchor.is_none() {
                        let [_, right, _, left] = o.room();
                        a.width = o.width + left + right;
                        if let Some(u) = v.last_mut() {
                            u.cut = true;
                        }
                    }
                    v.push(a);
                }
                RunContent::Equation(e) => {
                    let c = face(self);
                    v.push(crate::formula::atom(self, e, &t.prop, c));
                }
                RunContent::Field(c) => {
                    self.varies = true;
                    self.says_page |= self.in_body && matches!(c.kind, document::fields::LiveField::PageAt { .. });
                    let s = match &c.kind {
                        document::fields::LiveField::StyleRef(r) => self.heading_shown(c, r),
                        document::fields::LiveField::PageAt { after: 0, format } => self.page_at(0, *format),
                        document::fields::LiveField::PageTotal(format) => {
                            self.uses_total |= self.in_body;
                            self.shows_total = true;
                            self.page_total(format)
                        }
                        document::fields::LiveField::SectionPages(format) => {
                            self.uses_total |= self.in_body;
                            self.shows_sections = true;
                            self.section_pages(format)
                        }
                        document::fields::LiveField::PageAt { after, format } => {
                            self.uses_total |= self.in_body;
                            self.shows_total = true;
                            self.page_at(*after, *format)
                        }
                        _ => c.value(&self.doc.field_data, &crate::hyphenation::language(t.prop.lang)),
                    };
                    self.text(&s, &t.prop, source, &mut v)
                }
                RunContent::Gone(_) => {}
            }
            for a in &mut v[from..] {
                if source.fixed {
                    a.source = source;
                }
            }
            if let Some(b) = &self.bidi {
                if !matches!(t.content, RunContent::Text(_)) {
                    let l = b.level(source.begin as usize);
                    v[from..].iter_mut().for_each(|a| a.level = l);
                }
            }
        }
        if let Some((r, from)) = guide {
            self.guided(r, from, &mut v);
        }
        self.bidi = outer;
        // A place for the cursor in a list with no text or after a final line break.
        if !codes.is_empty() {
            pos = p.chunks.iter().map(|t| t.content.len() as u32).sum();
        }
        let brk = matches!(p.chunks.last(), Some(Run { content: RunContent::LineBreak, .. }));
        if complete && (brk || pos == 0 && !v.is_empty()) {
            let c = self.face_of(&p.end);
            let mut a = loose(Kind::Anchor, &p.end, c, false);
            a.source = SourcePos { p: p.id, begin: pos, ..Default::default() };
            a.level = p.prop.rtl as u8;
            v.push(a);
        }
        (v, complete)
    }

    /// Natural height: ascent and descent.
    fn metrics(a: &Atom) -> (f32, f32) {
        match &a.kind {
            Kind::Object(o) if o.anchor.is_none() => ((o.height + o.room()[0] + o.room()[2] + a.prop.raise).max(0.), (-a.prop.raise).max(0.)),
            Kind::Equation(e) => (e.height, e.depth),
            Kind::Turned(t) => (t.over, t.length - t.over),
            Kind::Object(_) | Kind::Anchor => (0., 0.),
            _ => {
                let t = a.prop.size;
                let (mut s, mut b) = ((a.face.ascent + a.face.line_gap) * t, a.face.descent * t);
                if a.prop.raise > 0. {
                    s += a.prop.raise;
                } else {
                    b -= a.prop.raise;
                }
                if a.prop.fx.emphasis == Emphasis::None { (s, b) } else { crate::letters::room_for_marks(a, s, b) }
            }
        }
    }

    pub(crate) fn empty_height(&mut self, p: &Paragraph) -> f32 {
        self.height_of(&p.end, &p.prop)
    }
    /// The height of a line of those letters.
    pub(crate) fn height_of(&mut self, letters: &PropC, p: &PropP) -> f32 {
        let c = self.face_of(letters);
        self.on_grid(p, (c.ascent + c.line_gap) * letters.size, c.descent * letters.size).0
    }

    /// The height of a line and where its letters stand.
    fn on_grid(&self, p: &PropP, asc: f32, desc: f32) -> (f32, f32) {
        if self.grid > 0. && !p.no_grid { snapped(self.grid, &p.line_spacing, asc, desc, self.doc.grid_plus_text.then_some(asc + desc)) } else { line_height(&p.line_spacing, asc, desc) }
    }

    /// Lays out the line that starts at atom `i`. `x0` and `x1`: limits relative to the column.
    pub(crate) fn line(&mut self, p: &Paragraph, v: &mut Vec<Atom>, i: usize, x0: f32, x1: f32, col_width: f32) -> (Line, usize) {
        let pr = &p.prop;
        let whole = self.whole_line.take();
        // Right to left, the line is laid out from the right edge, as if mirrored.
        let (x0, x1) = if pr.rtl { ((col_width - x1).max(0.), col_width - x0) } else { (x0, x1) };
        let first_line = i == 0;
        let left = x0.max(pr.left);
        let begin = if first_line { (pr.left + pr.first_line).max(x0.min(pr.left + pr.first_line)) } else { left };
        let begin = if x0 > 0. { begin.max(x0) } else { begin };
        let right = (col_width - pr.right).min(x1);
        let right = if right - begin < 6. { begin + 6f32.max((x1 - begin).min(36.)) } else { right };
        let mut pos: Vec<f32> = Vec::with_capacity(32);
        let mut x = begin;
        let mut j = i;
        // Last possible break: next atom.
        let mut cut: Option<usize> = None;
        let mut after_tab = 0;
        let mut shrunk = 0;
        // How much narrower the spaces may be, and how much wider they are wanted than those of the font.
        let (tightest, wider) = match pr.word_spaces {
            _ if !pr.align.is_justified() => (0., 0.),
            None => (if self.doc.shrink_spaces { 0.25 } else { 0. }, 0.),
            Some(w) => {
                let share = |v: u16| if v == 0 { 1. } else { v as f32 / 100. };
                ((1. - share(w.min)).max(0.), share(w.wanted) - 1.)
            }
        };
        // Where the words end at the latest: before the margin, by what is added to the spaces so far.
        let mut limit = if whole.is_some() { f32::INFINITY } else { right };
        let mut leaders: Vec<(f32, f32, char, usize)> = vec![];
        let mut forced_end = false;
        let mut manual_break = false;
        let mut brk = None;
        while j < v.len() {
            let a = &v[j];
            match &a.kind {
                Kind::LineBreak => {
                    pos.push(x);
                    j += 1;
                    forced_end = true;
                    manual_break = true;
                    break;
                }
                Kind::PageBreak | Kind::ColumnBreak => {
                    brk = Some(if matches!(a.kind, Kind::PageBreak) { Break::Page } else { Break::Column });
                    pos.push(x);
                    j += 1;
                    forced_end = true;
                    break;
                }
                Kind::Tab => {
                    let (until, leader) = self.tab_stop(pr, v, j, x, right);
                    if whole.is_none() && until > right + 0.5 && j > i && x > left + 1. && cut.is_some() {
                        // Does not fit: moves to the next line.
                        break;
                    }
                    if let Some(l) = leader {
                        leaders.push((x, until, l, j));
                    }
                    pos.push(x);
                    x = until;
                    j += 1;
                    cut = Some(j);
                    after_tab = j;
                    continue;
                }
                Kind::Hyphen(..) => {
                    // Left by an earlier layout: it only counts if the line ends here.
                    pos.push(x);
                    j += 1;
                    if v.get(j).is_some_and(|n| whole.is_some() || x + n.width <= right + 0.05) {
                        cut = Some(j);
                        continue;
                    }
                    x += v[j - 1].width;
                    break;
                }
                _ => {}
            }
            let hanging = matches!(a.kind, Kind::Space(_));
            // Up to this atom the line goes on past the margin: its spaces will be shrunk.
            if j < shrunk {
                pos.push(x);
                x += a.width;
                j += 1;
                cut = Some(j);
                continue;
            }
            if x + a.width > limit + 0.05 && !hanging && a.width > 0. {
                if shrunk == 0 && tightest > 0. && wider == 0. {
                    let c = cut.unwrap_or(j);
                    if let Some(end) = pos.get(c - i).or(Some(&x)).and_then(|p| shrink(&v[..], i.max(after_tab), c, *p, right, tightest)) {
                        shrunk = end;
                        continue;
                    }
                }
                // The word that starts here does not fit: part of it, with a hyphen.
                if (cut == Some(j) || j == i) && self.doc.hyphenation && !pr.no_hyphenation && self.may_hyphenate(p, i, limit - x) {
                    if let Some([m, g, n]) = self.hyphenate_atom(&v[j], limit - x) {
                        pos.push(x);
                        pos.push(x + m.width);
                        v[j] = m;
                        v.insert(j + 1, g);
                        v.insert(j + 2, n);
                        j += 2;
                        break;
                    }
                }
                if let Some(c) = cut.filter(|c| *c > i) {
                    j = c;
                    pos.truncate(c - i);
                    break;
                }
                // Nowhere to break: the word is split.
                let only = j == i || pos.iter().zip(&v[i..]).all(|(_, a)| a.width == 0.);
                if let Kind::Text(f) = &a.kind {
                    let f = f.clone();
                    let t = f.text.to_string();
                    let room = ((right - x) / a.size - 0.3).max(0.);
                    let mut b = if f.rtl { crate::bidi_line::fitting(&f, room) } else { f.byte_at(room) }.min(t.len());
                    while b > 0 && !t.is_char_boundary(b) {
                        b -= 1;
                    }
                    if b == 0 && only {
                        b = t.chars().next().map_or(0, char::len_utf8);
                    }
                    if b > 0 && b < t.len() {
                        let base = v[j].clone();
                        let mut half = |s: &str, from: usize| {
                            let f = shaped(self.f, &base.face, &base.prop, s, base.level % 2 == 1);
                            let f = spaced(f, &base.prop, base.size);
                            Atom { width: f.width * base.size, kind: Kind::Text(f), cut: true, source: SourcePos { begin: base.source.begin + if base.source.fixed { 0 } else { from as u32 }, ..base.source }, ..base.clone() }
                        };
                        // A long rest is split again on the next lines: its glyphs are taken as
                        // they are instead of shaping it again (a megabyte-long word took
                        // seconds, shaping the rest of each 4000-byte piece on every line).
                        let rest = f.tail(b).filter(|_| t.len() - b > 256).map(|r| {
                            let r = Arc::new(r);
                            Atom { width: r.width * base.size, kind: Kind::Text(r), cut: true, source: SourcePos { begin: base.source.begin + if base.source.fixed { 0 } else { b as u32 }, ..base.source }, ..base.clone() }
                        });
                        let m = half(&t[..b], 0);
                        let mut n = rest.unwrap_or_else(|| half(&t[b..], b));
                        n.cut = base.cut;
                        n.note = None;
                        v[j] = m;
                        v.insert(j + 1, n);
                        pos.push(x);
                        j += 1;
                        break;
                    }
                }
                if !only {
                    break;
                }
            }
            pos.push(x);
            x += v[j].width;
            if wider != 0. && hanging {
                limit -= v[j].width * wider;
            }
            j += 1;
            if v[j - 1].cut {
                cut = Some(j);
            }
        }
        if j == i {
            // Always advance.
            pos.push(x);
            j = i + 1;
        }
        pos.truncate(j - i);
        self.count_hyphen(p, &v[i..j], j);
        leaders.retain(|l| l.3 < j);
        let last = whole.unwrap_or(j >= v.len());
        let at = &v[i..j];
        // Usable width, without the trailing spaces.
        let mut useful = at.len();
        while useful > 0 && (matches!(at[useful - 1].kind, Kind::Space(_) | Kind::LineBreak | Kind::PageBreak | Kind::ColumnBreak)) {
            useful -= 1;
        }
        let end = if useful > 0 { pos[useful - 1] + at[useful - 1].width } else { begin };
        let excess = right - end;
        let mut extra = 0.;
        let mut moves = 0.;
        if (shrunk > 0 || wider < 0. || whole.is_some()) && excess < 0. {
            let n = at[after_tab.max(i) - i..useful].iter().filter(|a| matches!(a.kind, Kind::Space(_))).count();
            extra = excess / n.max(1) as f32;
        }
        if leaders.is_empty() && excess > 0. {
            let ends = last || forced_end && (!manual_break || self.doc.no_expand_break);
            match pr.align {
                Align::Center => moves = excess / 2.,
                Align::Right => moves = excess,
                Align::JustifiedCenter if ends => moves = excess / 2.,
                Align::Justified | Align::JustifiedAll | Align::JustifiedCenter if !ends || pr.align == Align::JustifiedAll => {
                    let n = at[after_tab.max(i) - i..useful.max(after_tab.max(i) - i)].iter().filter(|a| matches!(a.kind, Kind::Space(_))).count();
                    if n > 0 {
                        extra = excess / n as f32;
                    }
                }
                _ => {}
            }
        }
        let (mut asc, mut desc) = (0f32, 0f32);
        for a in at.iter().filter(|a| !matches!(a.kind, Kind::PageBreak)) {
            let (s, b) = Self::metrics(a);
            asc = asc.max(s);
            desc = desc.max(b);
        }
        if asc + desc == 0. {
            let c = self.face_of(&p.end);
            (asc, desc) = ((c.ascent + c.line_gap) * p.end.size, c.descent * p.end.size);
        }
        let has_object = at.iter().any(|a| matches!(&a.kind, Kind::Object(o) if o.anchor.is_none()));
        let (height, base) = match pr.line_spacing {
            // Images are not clipped by an exact line spacing.
            LineRule::Exact(e) if has_object && asc > e => (asc + desc, asc),
            // Multiple line spacing only enlarges the text, not the image.
            LineRule::Multiple(m) if has_object => {
                let letters = at.iter().filter(|a| matches!(a.kind, Kind::Text(_) | Kind::Space(_))).map(|a| a.face.height() * a.prop.size).fold(0., f32::max);
                let letters = if letters > 0. { letters } else { self.face_of(&p.end).height() * p.end.size };
                if self.grid > 0. && !pr.no_grid {
                    // Of the rows, those that the letters alone take.
                    let rows = if self.doc.grid_plus_text { letters } else { (letters / self.grid - 0.001).ceil().max(1.) * self.grid };
                    snapped(self.grid, &pr.line_spacing, asc, desc, Some(rows))
                } else {
                    (asc + desc + letters * (m - 1.).max(0.), asc)
                }
            }
            _ => self.on_grid(pr, asc, desc),
        };
        let lead = if self.grid > 0. && !pr.no_grid { 0. } else if matches!(pr.line_spacing, LineRule::Multiple(m) if m > 1.) || matches!(pr.line_spacing, LineRule::Added(_)) { (height - asc - desc).max(0.) } else { 0. };
        let mut l = Line { height, brk, base, lead, ..Default::default() };
        l.d.cmds.reserve_exact(at.len());
        l.d.texts.reserve_exact(at.len());
        let mut shift = moves;
        let mut changed = false;
        let nothing = {
            let c = self.face_of(&p.end);
            self.f.shape_text(&c, "")
        };
        // Place and width of each atom, asked in logical order, from the start of the line.
        let mut place = |k: usize| {
            let a = &at[k];
            let x = pos[k] + shift + a.offset;
            let mut w = a.width;
            if matches!(a.kind, Kind::Tab) {
                w = pos.get(k + 1).map_or(0., |s| s - pos[k]);
            }
            if matches!(a.kind, Kind::Hyphen(..)) && k + 1 < at.len() {
                w = 0.;
            }
            if extra != 0. && k < useful && k + i >= after_tab && matches!(a.kind, Kind::Space(_)) {
                w += extra;
                shift += extra;
            }
            if k >= useful && matches!(a.kind, Kind::Space(_)) {
                w = w.min((right - x).max(0.));
            }
            (x, w)
        };
        // Only a line with right-to-left text needs them all before drawing.
        let visual = crate::bidi_line::needed(pr.rtl, at).then(|| {
            let (mut xs, ws): (Vec<f32>, Vec<f32>) = (0..at.len()).map(&mut place).unzip();
            crate::bidi_line::reorder(at, &mut xs, &ws, useful, pr.rtl as u8);
            if pr.rtl {
                for (x, w) in xs.iter_mut().zip(&ws) {
                    *x = col_width - *x - w;
                }
            }
            (xs, ws)
        });
        // The links of the areas of the pictures.
        let mut areas = vec![];
        let mut around = vec![];
        for (k, a) in at.iter().enumerate() {
            let (x, w) = visual.as_ref().map_or_else(|| place(k), |v| (v.0[k], v.1[k]));
            let first = l.d.cmds.len();
            l.notes.extend(a.note);
            if let Some(c) = a.prop.background.filter(|_| w > 0. && k < useful.max(1)) {
                l.d.cmds.push(Command::Rect { x, y: base - asc, w, h: asc + desc, color: c });
            }
            // What is not text also takes a place, for the cursor and for copying.
            let empty = |l: &mut Line, w: f32, following| l.d.texts.push(PageText { turn: 0, angle: crate::Angle::NONE, x, y: 0., w, h: height, size: a.size, shape: nothing.clone(), following, source: a.source });
            match &a.kind {
                Kind::Text(f) | Kind::Space(f) => {
                    if matches!(a.kind, Kind::Text(_)) {
                        l.d.cmds.push(Command::Text {
                            x,
                            y: base - a.rise,
                            size: a.size,
                            color: self.change_color(a).or(a.prop.color).unwrap_or_else(|| auto(a.prop.background.or(pr.background).or(self.over))),
                            shape: f.clone(),
                            rotation: 0.,
                        });
                        if a.prop.fx.emphasis != Emphasis::None {
                            let color = self.change_color(a).or(a.prop.color).unwrap_or_else(|| auto(a.prop.background.or(pr.background).or(self.over)));
                            crate::letters::marks(&mut l.d.cmds, f, &a.face, x, base - a.rise, a.size, a.prop.fx.emphasis, color, a.prop.fx.opacity as f32 / 100.);
                        }
                    }
                    l.d.texts.push(PageText { turn: 0, angle: crate::Angle::NONE, x, y: 0., w, h: height, size: a.size, shape: f.clone(), following: After::Nothing, source: a.source });
                }
                Kind::Object(o) if o.anchor.is_none() => {
                    let mut d = self.object(&o.drawing, o.width, o.height);
                    self.cross_out(&mut d, o, &a.prop);
                    // The line keeps the place of what is turned; its box is still the one before turning.
                    let [_, _, below, before] = o.room();
                    let (left, top) = (x + before, base - o.height - a.prop.raise - below);
                    l.d.put(d, left, top);
                    areas.extend(o.areas().into_iter().rev().map(|([x, y, w, h], target)| PageLink { turn: 0., bbox: [left + x, top + y, w, h], target }));
                    if a.source != MARKER {
                        l.d.objects.push(crate::PageObject { bbox: [left, top, o.width, o.height], source: a.source, floating: false, turn: self.turn_of(&o.drawing), of_story: false, spills: std::mem::take(&mut self.spills) });
                    }
                    empty(&mut l, w, After::Nothing);
                }
                Kind::Equation(e) => {
                    crate::formula::draw(&mut l.d, e, x, base);
                    if let Some(color) = self.change_color(a) {
                        let gone = a.prop.change.as_ref().is_some_and(|c| c.kind == RevisionKind::Deleted);
                        let y = if gone { base - (e.height - e.depth) / 2. } else { base + e.depth };
                        l.d.cmds.push(Command::Line { x0: x, y0: y, x1: x + e.width, y1: y, thickness: (a.prop.size / 20.).max(0.5), color, dash: Dash::Solid });
                    }
                    empty(&mut l, w, After::Nothing);
                }
                Kind::Turned(t) => {
                    l.d.put(t.d.clone(), x, base - t.over);
                    changed |= a.prop.change.is_some() && self.doc.show_changes;
                    continue;
                }
                Kind::Object(o) => {
                    l.floats.push((o.clone(), a.prop.clone(), a.source));
                    empty(&mut l, 0., After::Nothing);
                }
                Kind::Tab => empty(&mut l, w, After::Tab),
                Kind::Hyphen(f, soft) => {
                    if k + 1 == at.len() {
                        let color = a.prop.color.unwrap_or_else(|| auto(a.prop.background.or(pr.background).or(self.over)));
                        l.d.cmds.push(Command::Text { x, y: base - a.rise, size: a.size, color, shape: f.clone(), rotation: 0. });
                    }
                    if *soft {
                        // Two bytes of the text with no width: the cursor can stand after it.
                        let shape = Arc::new(Shape { text: "\u{AD}".into(), faces: f.faces.clone(), glyphs: vec![], width: 0., rtl: false, look: Default::default() });
                        l.d.texts.push(PageText { turn: 0, angle: crate::Angle::NONE, x, y: 0., w: 0., h: height, size: a.size, shape, following: After::Nothing, source: a.source });
                    }
                }
                Kind::Anchor | Kind::LineBreak | Kind::PageBreak | Kind::ColumnBreak => empty(&mut l, 0., After::Nothing),
            }
            if k >= useful && useful > 0 {
                continue;
            }
            let rev = self.change_color(a);
            changed |= a.prop.change.is_some() && self.doc.show_changes;
            let color = rev.or(a.prop.color).unwrap_or_else(|| auto(a.prop.background.or(pr.background).or(self.over)));
            let g = (a.prop.size / 16.).max(0.5);
            let line = |o: &mut Vec<Command>, y: f32, thickness, color, dash| {
                if w > 0. {
                    o.push(Command::Line { x0: x, y0: y, x1: x + w, y1: y, thickness, color, dash });
                }
            };
            if let Some(side) = a.prop.fx.border.filter(|_| w > 0.) {
                let (over, under) = match &a.kind {
                    Kind::Text(_) | Kind::Space(_) | Kind::Tab => (a.face.ascent * a.size + a.rise, a.face.descent * a.size - a.rise),
                    _ => Self::metrics(a),
                };
                crate::letters::Around::add(&mut around, side, [x, base - over, x + w, base + under]);
            }
            if let Some(s) = a.prop.underline.filter(|u| *u != Underline::Words || !matches!(a.kind, Kind::Space(_))) {
                let y = base + a.prop.size * 0.12;
                let pt = match s {
                    Underline::Points => Dash::Points,
                    Underline::Dashed => Dash::Dashed,
                    _ => Dash::Solid,
                };
                // Its own colour, unless the text shows a tracked change.
                let color = rev.or(a.prop.underline_color).unwrap_or(color);
                match s {
                    Underline::Wave => wave(&mut l.d.cmds, x, y + g, w, g, color),
                    Underline::Thick => line(&mut l.d.cmds, y + g * 0.5, g * 2., color, pt),
                    _ => line(&mut l.d.cmds, y, g, color, pt),
                }
                if s == Underline::Double {
                    line(&mut l.d.cmds, y + g * 2., g, color, pt);
                }
            }
            if let Some((k, c)) = a.prop.overline.filter(|u| u.0 != Underline::Words || !matches!(a.kind, Kind::Space(_))) {
                let y = base - a.rise - a.size * 0.9;
                let color = rev.or(c).unwrap_or(color);
                match k {
                    Underline::Wave => wave(&mut l.d.cmds, x, y - g, w, g, color),
                    Underline::Thick => line(&mut l.d.cmds, y, g * 2., color, Dash::Solid),
                    Underline::Points => line(&mut l.d.cmds, y, g, color, Dash::Points),
                    Underline::Dashed => line(&mut l.d.cmds, y, g, color, Dash::Dashed),
                    _ => line(&mut l.d.cmds, y, g, color, Dash::Solid),
                }
                if k == Underline::Double {
                    line(&mut l.d.cmds, y - g * 2., g, color, Dash::Solid);
                }
            }
            let mut rule = |y: f32| {
                if w > 0. {
                    l.d.cmds.push(Command::Line { x0: x, y0: y, x1: x + w, y1: y, thickness: g, color, dash: Dash::Solid });
                }
            };
            let kind = a.prop.change.as_ref().filter(|_| rev.is_some()).map(|c| c.kind);
            if kind == Some(RevisionKind::Inserted) && a.prop.underline.is_none() {
                rule(base + a.prop.size * 0.12);
            }
            if a.prop.strike || kind == Some(RevisionKind::Deleted) {
                rule(base - a.rise - a.size * 0.26);
            } else if a.prop.double_strike {
                rule(base - a.rise - a.size * 0.26 - g);
                rule(base - a.rise - a.size * 0.26 + g);
            }
            if let Some(d) = a.prop.link.as_ref().filter(|_| w > 0.) {
                match l.d.links.last_mut() {
                    Some(e) if e.target == *d && (e.bbox[0] + e.bbox[2] - x).abs() < 1. => e.bbox[2] = x + w - e.bbox[0],
                    _ => l.d.links.push(PageLink { turn: 0., bbox: [x, 0., w, height], target: d.clone() }),
                }
            }
            if let Some(d) = a.prop.comment.as_ref().filter(|_| w > 0.) {
                match l.d.comments.last_mut() {
                    Some(e) if e.target == *d && (e.bbox[0] + e.bbox[2] - x).abs() < 1. => e.bbox[2] = x + w - e.bbox[0],
                    _ => {
                        l.d.comments.push(PageLink { turn: 0., bbox: [x, 0., w, height], target: d.clone() });
                        self.balloons(&mut l.d.balloons, d, x, height);
                    }
                }
            }
            if a.prop.fx.opacity < 100 {
                crate::letters::faded(&mut l.d.cmds[first..], a.prop.fx.opacity);
            }
            if a.prop.screen_only && l.d.cmds.len() > first {
                l.d.cmds.insert(first, Command::ScreenOnly(true));
                l.d.cmds.push(Command::ScreenOnly(false));
            }
        }
        around.into_iter().for_each(|b| b.draw(&mut l.d.cmds));
        // Over the link of the whole picture.
        l.d.links.append(&mut areas);
        for (a, b, c, k) in leaders {
            let at = &v[k];
            let f = self.f.shape_text(&at.face, &c.to_string());
            let step = f.width * at.size;
            if step <= 0. {
                continue;
            }
            // Aligned across lines: positions that are multiples of the step.
            // A line to write on has no gap after the text.
            let (from, n) = if c == '_' {
                (a, ((b - a) / step + 0.01).floor())
            } else {
                let first = (a / step).ceil();
                (first * step, (b / step).floor() - first)
            };
            let n = (n as i32).clamp(0, 600) as usize;
            if n > 0 {
                let f = self.f.shape_text(&at.face, &c.to_string().repeat(n));
                let x = from + moves;
                l.d.cmds.push(Command::Text {
                    x: if pr.rtl { col_width - x - n as f32 * step } else { x },
                    y: base,
                    size: at.size,
                    color: at.prop.color.unwrap_or(0),
                    shape: f,
                    rotation: 0.,
                });
            }
        }
        if let Some(d) = p.end.comment.as_ref().filter(|_| first_line) {
            self.balloons(&mut l.d.balloons, d, begin, height);
        }
        if changed || p.mark_revision.is_some() && self.doc.show_changes && last {
            // Bar in the margin, like in LibreOffice.
            let x = if pr.rtl { col_width + 10. } else { BAR };
            l.d.cmds.push(Command::Line { x0: x, y0: 0., x1: x, y1: height, thickness: 1., color: 0x404040, dash: Dash::Solid });
        }
        if let Some(t) = l.d.texts.last_mut() {
            t.following = if last {
                After::Paragraph
            } else if forced_end {
                After::Line
            } else {
                After::Nothing
            };
        }
        (l, j)
    }

    /// The comments that start there, for the margin.
    pub(crate) fn balloons(&mut self, v: &mut Vec<Balloon>, ids: &str, x: f32, h: f32) {
        self.varies = true;
        for i in ids.split(' ').filter_map(|i| i.parse::<usize>().ok()) {
            if let Some(c) = self.doc.comments.get(i).filter(|_| !v.iter().any(|g| g.comment == i)) {
                v.push(Balloon { x, y: 0., h, comment: i, data: Arc::new(c.clone()) });
            }
        }
    }

    /// Of the letters with no colour of their own.
    pub(crate) fn auto_color(&self) -> Color {
        auto(self.over)
    }
    /// Colour of the author of a change, if they are shown.
    fn change_color(&self, a: &Atom) -> Option<u32> {
        let c = a.prop.change.as_ref().filter(|c| c.kind != RevisionKind::Format && self.doc.show_changes)?;
        Some(author_color(&c.author))
    }

    /// An object that was deleted has a cross over it, like in LibreOffice: a line through it, as
    /// that of the text, is not seen on a picture.
    pub(crate) fn cross_out(&self, d: &mut DrawList, o: &Object, prop: &PropC) {
        let Some(c) = prop.change.as_ref().filter(|c| c.kind == RevisionKind::Deleted && self.doc.show_changes) else { return };
        let (w, h, color) = (o.width, o.height, author_color(&c.author));
        for (y0, y1) in [(0., h), (h, 0.)] {
            d.cmds.push(Command::Line { x0: 0., y0, x1: w, y1, thickness: 1.5, color, dash: Dash::Solid });
        }
    }

    fn tab_stop(&self, p: &PropP, v: &[Atom], j: usize, x: f32, right: f32) -> (f32, Option<char>) {
        let french = (p.first_line < 0. && x < p.left - 0.5).then_some(p.left);
        let t = p.tabs.iter().find(|t| t.pos > x + 0.5);
        if let Some(i) = french.filter(|i| t.is_none_or(|t| t.pos > *i)) {
            return (i, None);
        }
        let Some(t) = t else {
            let d = self.doc.default_tab.max(1.);
            return (((x + 0.5) / d).floor() * d + d, None);
        };
        // Some indexes put the tab beyond the margin: it is brought inside so the number shows.
        let pos = if t.pos > right && t.kind != Align::Left { right.max(x) } else { t.pos };
        if t.kind == Align::Left && !t.decimal {
            return (pos, t.leader);
        }
        let mut w = 0.;
        for a in &v[j + 1..] {
            match &a.kind {
                Kind::Tab | Kind::LineBreak | Kind::PageBreak | Kind::ColumnBreak => break,
                Kind::Text(f) if t.decimal => {
                    if let Some(i) = f.text.find([',', '.']) {
                        w += f.advance_to(i) * a.size;
                        break;
                    }
                    w += a.width;
                }
                _ => w += a.width,
            }
        }
        // One in the centre that was beyond the margin ends there, as the others.
        let k = if t.kind == Align::Center && t.pos <= right { 0.5 } else { 1. };
        ((pos - w * k).max(x), t.leader)
    }
}

/// Whether the word that starts at `c` (at `x`), too long for the line, fits by making its spaces
/// narrower, `most` of them at most: the atom after the word. As Word 2013 and LibreOffice: a quarter, if nothing else is said, and only if
/// stretching the line without the word would change the spaces much more.
fn shrink(v: &[Atom], from: usize, c: usize, x: f32, right: f32, most: f32) -> Option<usize> {
    let mut end = c;
    let mut word = 0.;
    while let Some(a) = v.get(end).filter(|a| matches!(a.kind, Kind::Text(_) | Kind::Anchor)) {
        word += a.width;
        end += 1;
        if a.cut {
            break;
        }
    }
    let before = v.get(from..c)?;
    let is_space = |a: &&Atom| matches!(a.kind, Kind::Space(_));
    let spaces: f32 = before.iter().filter(is_space).map(|a| a.width).sum();
    let last: f32 = before.iter().rev().take_while(is_space).map(|a| a.width).sum();
    let over = x + word - right;
    if end == c || over <= 0. || spaces <= last || over > spaces * most {
        return None;
    }
    let stretched = (right - (x - last)) / (spaces - last);
    (stretched >= 2.4 * over / spaces).then_some(end)
}

/// Whether the pairs of letters are brought closer. Word does not unless told to.
pub(crate) fn kerned(c: &PropC) -> bool {
    c.kern > 0. && c.size >= c.kern
}

/// Automatic colour: white on dark backgrounds, whether of the letters, their paragraph, or the
/// cell, the shape or the page they are in.
fn auto(background: Option<Color>) -> Color {
    match background {
        Some(c) if ooxml::shade::is_dark(c, 1.) => 0xFFFFFF,
        _ => 0,
    }
}

/// Line height and baseline position.
/// The same where the page has a grid: whole rows of it, with the letters in the middle of them.
/// `text`: a multiple only enlarges this height, that of the letters, and not the rows.
fn snapped(grid: f32, i: &LineRule, asc: f32, desc: f32, text: Option<f32>) -> (f32, f32) {
    let n = asc + desc;
    let rows = ((n / grid - 0.001).ceil().max(1.) * grid).max(n);
    let (h, room) = match i {
        LineRule::Exact(v) => (*v, *v),
        LineRule::Multiple(m) => (rows + text.unwrap_or(rows) * (m - 1.).max(0.), rows),
        LineRule::AtLeast(v) => (rows.max(*v), rows.max(*v)),
        LineRule::Added(v) => (rows + v, rows),
    };
    (h, (room - n) / 2. + asc)
}
fn line_height(i: &LineRule, asc: f32, desc: f32) -> (f32, f32) {
    let n = asc + desc;
    match i {
        LineRule::Multiple(m) => {
            // In whole twips, as LibreOffice: a page of lines would add up to more than a point.
            let h = ((n * 20.).round() * m + 0.01).floor() / 20.;
            // What is added goes under the text; what is taken off, from above.
            (h, if *m >= 1. { asc } else { h - desc * m })
        }
        LineRule::AtLeast(v) => (n.max(*v), n.max(*v) - desc),
        LineRule::Added(v) => (n + v, asc),
        LineRule::Exact(v) => (*v, v - (desc + (v - n).min(0.) * 0.2).max(v * 0.15)),
    }
}

#[cfg(test)]
mod tests {
    /// Letter by letter, as it is said.
    fn slowly(s: &str) -> Vec<(usize, usize, bool, bool)> {
        let (mut v, mut begin, mut spacing) = (vec![], 0, None);
        let mut it = s.char_indices().peekable();
        while let Some((i, c)) = it.next() {
            let end = i + c.len_utf8();
            let es = matches!(c, ' ' | '\u{2003}' | '\u{2002}' | '\u{3000}');
            if spacing.is_some_and(|e| e != es) && i > begin {
                v.push((begin, i, spacing == Some(true), spacing == Some(true)));
                begin = i;
            }
            spacing = Some(es);
            let next = it.peek().map(|x| x.1);
            let dash = matches!(c, '-' | '–' | '—') && i > begin && next.is_some_and(|x| x.is_alphabetic());
            if !es && (dash || super::ideograph(c) || next.is_some_and(super::ideograph) || c == '\u{200b}') || end - begin > 4000 {
                v.push((begin, end, es, true));
                (begin, spacing) = (end, None);
            }
        }
        if begin < s.len() {
            v.push((begin, s.len(), spacing == Some(true), spacing == Some(true)));
        }
        v
    }
    #[test]
    fn the_pieces_of_a_text_are_the_same_in_fewer_steps() {
        let some = ["a", "word", " ", "  ", "-", "–", "é", "漢", "\u{200b}", "\u{3000}", "\u{2003}", "7", ".", "\u{301}", "—x", "b-", "ñandú"];
        let mut x = 7u64;
        let mut random = |n: usize| {
            x = x.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
            (x >> 33) as usize % n
        };
        let check = |s: &str| {
            let mut v = vec![];
            super::pieces(s, &mut v);
            assert_eq!(v, slowly(s), "{s:?}");
        };
        for _ in 0..20_000 {
            let s: String = (0..random(12)).map(|_| some[random(some.len())]).collect();
            check(&s);
        }
        for n in 3990..4010 {
            for end in some {
                check(&format!("{}{end}{}{end}b", "x".repeat(n), "y".repeat(4000)));
            }
        }
    }
}

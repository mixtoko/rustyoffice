//! Stacked text (`wordArtVert`): the letters stay upright, one under another, and each line is a
//! column.
use super::*;

/// One letter of a column, with its accents.
struct One {
    /// Paragraph, letter of it, and its bytes in the logical text.
    para: usize,
    letter: usize,
    text: String,
    begin: usize,
    end: usize,
    /// How far down it goes.
    high: f32,
}
#[derive(Default)]
struct Column {
    v: Vec<One>,
    wide: f32,
    high: f32,
    /// What is before it: the space between paragraphs.
    before: f32,
    para: usize,
}

/// Accents, and what changes the letter before it: they are never on their own.
fn joins(c: char) -> bool {
    matches!(c as u32, 0x300..=0x36F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x200D | 0x20D0..=0x20FF | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F | 0x1F3FB..=0x1F3FF)
}

impl Slide<'_, '_> {
    /// Places the text in its box, margins already out. The first column goes on the left, or on
    /// the right with `rtl`.
    pub(super) fn stacked(&mut self, tx: &Node, h: &Inheritance, [x, y, w, a]: [f32; 4], anchor: f32, rtl: bool, o: &mut Batch) {
        let (scale, wrap) = (fit_scale(&h.bodies).0, h.bodies.iter().find_map(|c| c.attr("wrap")) != Some("none"));
        let mut counts = [0; 9];
        let mut ps: Vec<Paragraph> = vec![];
        for (k, p) in tx.all_items("p").enumerate() {
            if self.m.letters == 0 {
                break;
            }
            let mut q = self.paragraph(p, h, &mut counts, scale, 1e6);
            q.para = k;
            self.m.letters = self.m.letters.saturating_sub(1 + q.pieces.iter().map(|p| if let Piece::Word { text, .. } = p { text.len() } else { 1 }).sum::<usize>());
            ps.push(q);
        }
        let as_it_is = self.m.font_lines;
        let mut columns: Vec<Column> = vec![];
        for (k, p) in ps.iter().enumerate() {
            let size = |l: Option<&Char>| l.map_or((21.6, 18.), |l| ((l.face.line(as_it_is).0 + l.face.line(as_it_is).1) * l.size, l.size));
            let first = size(p.letters.first().or(p.is_blank.as_ref()));
            let new = |before: f32| Column { wide: first.0, before, para: k, ..Default::default() };
            columns.push(new(if k == 0 { 0. } else { self.m.gap(&ps[k - 1], p) }));
            for piece in &p.pieces {
                match piece {
                    Piece::Break => columns.push(new(0.)),
                    Piece::Tab(_) => {
                        if let Some(c) = columns.last_mut() {
                            c.high += first.0;
                        }
                    }
                    // Laid down, what it says in a line.
                    Piece::Equation(letter, e) => {
                        let high = size(p.letters.get(*letter)).0;
                        if wrap && columns.last().is_some_and(|c| !c.v.is_empty() && c.high + high > a + 0.1) {
                            columns.push(new(0.));
                        }
                        if let Some(c) = columns.last_mut() {
                            (c.high, c.wide) = (c.high + high, c.wide.max(high));
                            c.v.push(One { para: k, letter: *letter, text: e.said.clone(), begin: e.begin, end: e.end, high });
                        }
                    }
                    Piece::Word { letter, text, begin, end, .. } => {
                        let high = size(p.letters.get(*letter)).0 + p.letters.get(*letter).map_or(0., |l| l.spacing);
                        let mut v: Vec<One> = vec![];
                        // As many in the logical text as drawn: each has its place in it.
                        let whole = p.logical.get(*begin..*end).unwrap_or("");
                        let each = whole.chars().count() == text.chars().count();
                        let mut at = whole.char_indices().map(|c| c.0).chain([whole.len()]);
                        let mut from = at.next().unwrap_or(0);
                        for c in text.chars() {
                            let to = at.next().unwrap_or(from);
                            let (b, e) = if each { (begin + from, begin + to) } else { (*begin, *end) };
                            from = to;
                            match v.last_mut() {
                                Some(l) if joins(c) || l.text.ends_with('\u{200D}') => {
                                    l.text.push(c);
                                    l.end = e;
                                }
                                _ => v.push(One { para: k, letter: *letter, text: c.into(), begin: b, end: e, high }),
                            }
                        }
                        let useful = v.iter().filter(|c| c.text != " ").map(|c| c.high).sum::<f32>();
                        // A whole word goes to the next column if it fits there.
                        if wrap && columns.last().is_some_and(|c| !c.v.is_empty() && c.high + useful > a + 0.1) && useful <= a {
                            columns.push(new(0.));
                        }
                        for l in v {
                            if wrap && columns.last().is_some_and(|c| !c.v.is_empty() && c.high + l.high > a + 0.1) && l.text != " " {
                                columns.push(new(0.));
                            }
                            if let Some(c) = columns.last_mut() {
                                c.high += l.high;
                                c.wide = c.wide.max(l.high);
                                c.v.push(l);
                            }
                        }
                    }
                }
            }
        }
        let total: f32 = columns.iter().map(|c| c.before + c.wide).sum();
        let mut from = (w - total) * if total > w { 0. } else { anchor };
        let edit = self.m.edit;
        o.pars.extend(ps.iter_mut().filter_map(|p| p.info.take()));
        let mut line = 0;
        for c in &columns {
            from += c.before;
            let left = if rtl { x + w - from - c.wide } else { x + from };
            from += c.wide;
            let p = &ps[c.para];
            let spare = (a - c.high) * match p.align {
                1 => 0.5,
                2 => 1.,
                _ => 0.,
            };
            let mut top = y + spare.max(0.);
            let place = |line: usize, begin: usize, end: usize, x: f32, y: f32, h: f32, l: &Char, shape: Arc<Shape>| Checkpoint { para: c.para, begin, end, line, x, y, h, size: l.size, shape, log: p.logical.get(begin..end).unwrap_or("").into(), letter: l.info() };
            if let (true, true, Some(l)) = (edit, c.v.is_empty(), p.letters.first().or(p.is_blank.as_ref())) {
                let at = if p.letters.is_empty() { 0 } else { p.logical.len() };
                o.checkpoints.push(place(line, at, at, left + c.wide / 2., top, c.wide, l, self.m.fonts.shape_text(&l.face, "")));
                line += 1;
            }
            for l in &c.v {
                let e = &ps[l.para].letters[l.letter];
                let shape = self.m.fonts.shape_text(&e.face, &l.text);
                let wide = shape.width * e.size;
                let px = left + (c.wide - wide) / 2.;
                if let Some(c) = e.background {
                    o.cmds.push(Command::Rect { x: px, y: top, w: wide, h: l.high, color: c });
                }
                let base = top + e.face.line(as_it_is).0 * e.size;
                if l.text != " " {
                    o.cmds.push(Command::Text { x: px, y: base - e.rise, size: e.size, color: e.color, shape: shape.clone(), rotation: 0. });
                }
                if let Some(u) = &e.link {
                    o.links.push(PageLink { turn: 0., bbox: [px, top, wide, l.high], target: u.clone() });
                }
                if edit {
                    o.checkpoints.push(place(line, l.begin, l.end, px, top, l.high, e, shape.clone()));
                    line += 1;
                }
                o.texts.push(PageText { turn: 0, angle: layout::Angle::NONE, x: px, y: top, w: wide, h: l.high, size: e.size, shape, following: After::Nothing, source: e.source() });
                top += l.high;
            }
            if let Some(t) = o.texts.last_mut() {
                t.following = After::Paragraph;
            }
        }
    }
}

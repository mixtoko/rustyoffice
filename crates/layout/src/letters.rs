//! What some letters have beyond their font: what it is asked for, how much is seen through them
//! and whether they are turned.
use crate::pages::Engine;
use crate::paragraph::{kerned, Atom, Kind};
use crate::{DrawList, SourcePos};
use document::ruby::Ruby;
use document::{Emphasis, Paragraph, PropC, RevisionKind, Side};
use render::{Command, Dash, Face, Figure, Fonts, LineJoin, Paint, Shape, Stroke};
use std::sync::Arc;

/// The letters of a run, with the features of its font that it asks for.
#[inline]
pub(crate) fn shaped(f: &mut Fonts, face: &Arc<Face>, prop: &PropC, t: &str, rtl: bool) -> Arc<Shape> {
    match &prop.features {
        None => f.shape_dir(face, t, kerned(prop), rtl),
        Some(x) => f.shape_with(face, t, kerned(prop), rtl, x),
    }
}

/// How much higher a line is with marks of emphasis: a quarter of its letters, as LibreOffice.
#[cold]
#[inline(never)]
pub(crate) fn room_for_marks(a: &Atom, over: f32, under: f32) -> (f32, f32) {
    let more = (a.face.ascent + a.face.descent) * a.size / 4.;
    if a.prop.fx.emphasis == Emphasis::Under { (over, under + more) } else { (over + more, under) }
}
/// The mark over or under each letter of a text that starts at `x`; `y` is its baseline.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
pub fn marks(o: &mut Vec<Command>, f: &Shape, face: &Face, x: f32, y: f32, size: f32, kind: Emphasis, color: u32, alpha: f32) {
    let h = (face.ascent + face.descent) * size / 4.;
    let y = if kind == Emphasis::Under { y + face.descent * size + h / 2. } else { y - face.ascent * size - h / 2. };
    let mut at = x;
    for g in &f.glyphs {
        let middle = at + g.advance * size / 2.;
        at += g.advance * size;
        let seen = f.text.get(g.byte as usize..).and_then(|t| t.chars().next()).is_some_and(|c| !c.is_whitespace() && !c.is_control());
        if !seen || g.advance <= 0. {
            continue;
        }
        let ring = |r: f32| (0..16).map(|k| (k as f32 * std::f32::consts::PI / 8.).sin_cos()).map(|(s, c)| (middle + r * c, y + r * s)).collect::<Vec<_>>();
        let (points, open) = match kind {
            Emphasis::Circle => (ring(h * 0.35), true),
            // Thin where it starts, and round where it ends.
            Emphasis::Comma => ([(-0.3, -0.35), (0.05, -0.15), (0.28, 0.12), (0.3, 0.28), (0.2, 0.36), (0.06, 0.3), (-0.08, 0.05)].map(|(a, b)| (middle + a * h, y + b * h)).to_vec(), false),
            _ => (ring(h * 0.25), false),
        };
        let stroke = Stroke { thickness: h * 0.12, color, alpha, dash: Dash::Solid, cap: Default::default(), join: LineJoin::Round };
        o.push(Command::Figure(Box::new(Figure { contours: vec![(points, true)], fill: (!open).then_some(Paint::Solid(color, alpha)), stroke: open.then_some(stroke) })));
    }
}

/// The lines of some letters are seen through as much as they are.
pub(crate) fn faded(v: &mut [Command], opacity: u8) {
    let alpha = opacity as f32 / 100.;
    for c in v {
        if let Command::Line { x0, y0, x1, y1, thickness, color, dash: Dash::Solid } = c {
            if y0 == y1 {
                *c = Command::Overlay { x: *x0, y: *y0 - *thickness / 2., w: *x1 - *x0, h: *thickness, color: *color, alpha };
            }
        }
    }
}

/// The words of a text, with the byte where each one is.
pub fn words(t: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    t.split_inclusive(char::is_whitespace).filter_map(move |w| {
        let from = at;
        at += w.len();
        Some((from, w.trim_end())).filter(|w| !w.1.is_empty())
    })
}

/// A line around some letters, while more of them with the same one come.
pub(crate) struct Around {
    pub side: Side,
    /// Left, top, right and bottom.
    pub to: [f32; 4],
}
impl Around {
    /// Adds a piece to the last one, if it goes on, or to one of its own.
    pub fn add(v: &mut Vec<Around>, side: Side, to: [f32; 4]) {
        match v.last_mut().filter(|l| l.side == side && ((l.to[2] - to[0]).abs() < 0.5 || (l.to[0] - to[2]).abs() < 0.5)) {
            Some(l) => l.to = [l.to[0].min(to[0]), l.to[1].min(to[1]), l.to[2].max(to[2]), l.to[3].max(to[3])],
            None => v.push(Around { side, to }),
        }
    }
    pub fn draw(self, o: &mut Vec<Command>) {
        let away = self.side.space + self.side.thickness / 2.;
        around(o, self.side, [self.to[0] - away, self.to[1] - away, self.to[2] + away, self.to[3] + away], 1.);
    }
}
/// A line on the four sides of a box (left, top, right and bottom), at a scale.
pub fn around(o: &mut Vec<Command>, side: Side, [x0, y0, x1, y1]: [f32; 4], scale: f32) {
    let l = Some(Side { thickness: side.thickness * scale, ..side });
    for (a, b, c, d) in [(x0, y0, x1, y0), (x1, y0, x1, y1), (x0, y1, x1, y1), (x0, y0, x0, y1)] {
        crate::table::side(o, &l, a, b, c, d);
    }
}

/// Letters that go up or down the line, laid out as a line of their own and turned.
#[derive(Clone, Debug)]
pub(crate) struct Turned {
    pub d: DrawList,
    /// How long the text is, and how much of it is over the baseline.
    pub length: f32,
    pub over: f32,
}
/// Longest piece in one go: it makes the line as high.
const LONGEST: f32 = 400.;

impl Engine<'_> {
    /// The atoms from `from` on, which are under a phonetic guide, become one piece with it over
    /// them. If there is more than text there, or a line of it, they stay as they are.
    #[inline(never)]
    pub(crate) fn guided(&mut self, r: &Ruby, from: usize, v: &mut Vec<Atom>) {
        let plain = |a: &Atom| matches!(a.kind, Kind::Text(_) | Kind::Space(_)) && a.note.is_none();
        let mut width: f32 = v[from..].iter().map(|a| a.width).sum();
        if from == v.len() || width > LONGEST || !v[from..].iter().all(plain) {
            return;
        }
        let mut own = v.split_off(from);
        let face = self.face_of(&r.prop);
        let size = r.prop.size;
        let mut shape = crate::paragraph::spaced(shaped(self.f, &face, &r.prop, &r.text, false), &r.prop, size);
        let wide = shape.width * size;
        let mut x = 0.;
        if wide <= width {
            let (gap, start) = r.align.spread(shape.glyphs.len(), width - wide);
            shape = crate::paragraph::letter_space(&shape, gap / size);
            x = start;
        } else {
            let letters = |a: &Atom| if let Kind::Text(f) | Kind::Space(f) = &a.kind { f.glyphs.len() } else { 0 };
            let (gap, start) = r.align.spread(own.iter().map(letters).sum(), wide - width);
            for a in &mut own {
                a.width += gap * letters(a) as f32;
                a.offset += start;
                if let (Kind::Text(f) | Kind::Space(f), true) = (&mut a.kind, gap > 0.) {
                    *f = crate::paragraph::letter_space(f, gap / a.size);
                }
            }
            width = wide;
        }
        let (last, first) = (&own[own.len() - 1], &own[0]);
        let (cut, level, size_of, own_face, source) = (last.cut, first.level, first.prop.size, first.face.clone(), first.source);
        let bare = Arc::new(PropC { background: None, underline: None, overline: None, strike: false, double_strike: false, link: None, comment: None, ruby: None, ..(*first.prop).clone() });
        let changed = self.doc.show_changes && own.iter().any(|a| a.prop.change.is_some());
        let p = Paragraph { end: bare.clone(), ..Default::default() };
        let grid = std::mem::take(&mut self.grid);
        let (mut l, _) = self.line(&p, &mut own, 0, 0., width + 100., width + 100.);
        self.grid = grid;
        if changed {
            l.d.cmds.pop();
        }
        if let Some(t) = l.d.texts.last_mut() {
            t.following = crate::After::Nothing;
        }
        let (ascent, descent) = ((face.ascent + face.line_gap) * size, face.descent * size);
        let raise = r.raise.unwrap_or(l.base + descent);
        let over = l.base.max(raise + ascent);
        let mut d = DrawList::default();
        d.put(l.d, 0., over - l.base);
        let color = bare.change.as_ref().filter(|c| changed && c.kind != RevisionKind::Format).map(|c| crate::author_color(&c.author)).or(r.prop.color).unwrap_or_else(|| self.auto_color());
        d.cmds.push(Command::Text { x, y: over - raise, size, color, shape, rotation: 0. });
        v.push(Atom {
            width,
            kind: Kind::Turned(Arc::new(Turned { d, length: over + l.height - l.base, over })),
            cut,
            prop: bare,
            face: own_face,
            size: size_of,
            rise: 0.,
            note: None,
            offset: 0.,
            source: SourcePos { fixed: false, ..source },
            level,
        });
    }
    /// The text of a run turned a quarter: a piece that takes in the line what it is high.
    #[inline(never)]
    pub(crate) fn turned_text(&mut self, s: &str, prop: &Arc<PropC>, source: SourcePos, v: &mut Vec<Atom>) {
        let turn = if prop.fx.turn == 270 { 1 } else { -1 };
        let mut flat = (**prop).clone();
        flat.fx.turn = 0;
        let flat = Arc::new(flat);
        let outer = self.bidi.take();
        let mut own = vec![];
        self.text(s, &flat, source, &mut own);
        self.bidi = outer;
        // The box is of the whole line: what the letters have behind them is drawn with them.
        let bare = Arc::new(PropC { background: None, underline: None, overline: None, strike: false, double_strike: false, link: None, comment: None, ..(*flat).clone() });
        let p = Paragraph { end: bare.clone(), ..Default::default() };
        let changed = prop.change.is_some() && self.doc.show_changes;
        let mut own = own.into_iter().peekable();
        while own.peek().is_some() {
            let (mut length, mut piece) = (0., vec![]);
            while let Some(a) = own.next_if(|a| piece.is_empty() || length + a.width <= LONGEST) {
                length += a.width;
                piece.push(a);
            }
            let level = piece[0].level;
            let (face, source) = (piece[0].face.clone(), piece[0].source);
            // The line it is in follows the grid of the page, not this one.
            let grid = std::mem::take(&mut self.grid);
            let (mut l, _) = self.line(&p, &mut piece, 0, 0., length + 100., length + 100.);
            self.grid = grid;
            if changed {
                // The bar in the margin is that of the line it is in.
                l.d.cmds.pop();
            }
            if let Some(t) = l.d.texts.last_mut() {
                t.following = crate::After::Nothing;
            }
            let (ascent, descent) = ((face.ascent + face.line_gap) * prop.size, face.descent * prop.size);
            let d = l.d.turned(turn, length, l.height);
            v.push(Atom {
                width: l.height,
                kind: Kind::Turned(Arc::new(Turned { d, length, over: (length + ascent - descent) / 2. })),
                cut: true,
                prop: bare.clone(),
                face,
                size: prop.size,
                rise: 0.,
                note: None,
                offset: 0.,
                source: SourcePos { fixed: false, ..source },
                level,
            });
        }
    }
}

//! What some letters have beyond their font: what it is asked for, how much is seen through them
//! and whether they are turned.
use crate::pages::Engine;
use crate::paragraph::{kerned, Atom, Kind};
use crate::{DrawList, SourcePos};
use document::{Emphasis, Paragraph, PropC};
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

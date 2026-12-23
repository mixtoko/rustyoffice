//! TeX-style math layout with the measurements of the MATH table: script sizes, axis,
//! heights and depths, and spacing between atoms by class.
use crate::font::{font, k, Mat, Part};
use crate::letters::{class, stylize, symbol, Class};
use crate::model::*;
use render::fonts::Glyph;
use render::{Color, Shape, Fonts, Command};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// An equation ready to draw: origin on the baseline, `y` downwards.
#[derive(Debug, Clone, Default)]
pub struct Drawn {
    pub width: f32,
    /// Above the baseline.
    pub height: f32,
    /// Below.
    pub depth: f32,
    pub commands: Vec<Command>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Level {
    D,
    T,
    S,
    SS,
}
/// TeX style: size and whether it is cramped (superscripts are not raised as much).
#[derive(Clone, Copy, Debug)]
struct Est {
    n: Level,
    cramped: bool,
}
impl Est {
    fn index(self) -> Level {
        match self.n {
            Level::D | Level::T => Level::S,
            _ => Level::SS,
        }
    }
    fn sup(self) -> Est {
        Est { n: self.index(), ..self }
    }
    fn sub(self) -> Est {
        Est { n: self.index(), cramped: true }
    }
    fn num(self) -> Est {
        let n = match self.n {
            Level::D => Level::T,
            Level::T => Level::S,
            _ => Level::SS,
        };
        Est { n, ..self }
    }
    fn den(self) -> Est {
        Est { cramped: true, ..self.num() }
    }
    fn tighten(self) -> Est {
        Est { cramped: true, ..self }
    }
    fn large(self) -> bool {
        matches!(self.n, Level::D | Level::T)
    }
}

#[derive(Clone, Debug, Default)]
struct Rect {
    w: f32,
    h: f32,
    d: f32,
    /// Italic correction of the last glyph.
    ic: f32,
    /// Where an accent goes, if it is a single glyph that says so.
    accent: Option<f32>,
    /// A single character: scripts do not look at its height.
    simple: bool,
    /// Position of the `&` alignment marks.
    marks: Vec<f32>,
    /// Starts with an opening delimiter: no space after a function name.
    opener: bool,
    cmds: Vec<Command>,
}
impl Rect {
    fn put(&mut self, mut o: Rect, dx: f32, dy: f32) {
        for x in &mut o.cmds {
            move_to(x, dx, dy);
        }
        self.cmds.append(&mut o.cmds);
    }
}
fn move_to(o: &mut Command, dx: f32, dy: f32) {
    match o {
        Command::Rect { x, y, .. } | Command::Overlay { x, y, .. } | Command::Text { x, y, .. } | Command::Image { x, y, .. } | Command::Clip { x, y, .. } => {
            *x += dx;
            *y += dy;
        }
        Command::Line { x0, y0, x1, y1, .. } => {
            *x0 += dx;
            *x1 += dx;
            *y0 += dy;
            *y1 += dy;
        }
        Command::Polygon { points, .. } => points.iter_mut().for_each(|p| {
            p.0 += dx;
            p.1 += dy;
        }),
        Command::Figure(g) => g.transform(&|p| (p.0 + dx, p.1 + dy)),
        Command::EndClip | Command::ScreenOnly(_) => {}
    }
}

#[derive(Debug)]
enum Atom {
    Rect(Class, Rect),
    /// Fixed space that does not count for the class rules.
    Stub(f32),
    /// No space between what comes before and what comes after.
    Tight,
    /// Alignment point (`&`).
    Mark,
}

struct M<'a> {
    f: &'a mut Fonts,
    m: &'a Mat,
    size: f32,
    color: Color,
    depth: usize,
}

const MAX_DEPTH: usize = 40;

/// Space between classes, in 1/18 em (3 thin, 4 medium, 5 thick); negative only at large size.
fn space(a: Class, b: Class) -> i8 {
    use Class::*;
    let row = match a {
        Ord => [0, 3, -4, -5, 0, 0, 0, -3],
        Op => [3, 3, 0, -5, 0, 0, 0, -3],
        Bin => [-4, -4, 0, 0, -4, 0, 0, -4],
        Rel => [-5, -5, 0, 0, -5, 0, 0, -5],
        Open => [0; 8],
        Close => [0, 3, -4, -5, 0, 0, 0, -3],
        Punt => [-3, -3, 0, -3, -3, -3, -3, -3],
        Interior => [-3, 3, -4, -5, -3, 0, -3, -3],
    };
    let i = match b {
        Ord => 0,
        Op => 1,
        Bin => 2,
        Rel => 3,
        Open => 4,
        Close => 5,
        Punt => 6,
        Interior => 7,
    };
    row[i]
}

/// Accents in their combining character form, which is the one that has an attachment in the MATH table.
fn merger(c: char) -> char {
    match c {
        '^' | 'ˆ' => '\u{302}',
        '~' | '˜' => '\u{303}',
        '¯' | '‾' => '\u{305}',
        '→' => '\u{20D7}',
        '←' => '\u{20D6}',
        '˙' => '\u{307}',
        '¨' => '\u{308}',
        '´' => '\u{301}',
        '`' => '\u{300}',
        '˘' => '\u{306}',
        'ˇ' => '\u{30C}',
        '˚' => '\u{30A}',
        _ => c,
    }
}

impl M<'_> {
    fn size(&self, e: Est) -> f32 {
        match e.n {
            Level::D | Level::T => self.size,
            Level::S => self.size * self.m.k(k::SCRIPT_SCALE).clamp(30., 100.) / 100.,
            Level::SS => self.size * self.m.k(k::SCRIPT_SCRIPT_SCALE).clamp(25., 100.) / 100.,
        }
    }
    /// From font units to points.
    fn u(&self, e: Est) -> f32 {
        self.size(e) / self.m.upem
    }
    fn c(&self, i: usize, e: Est) -> f32 {
        self.m.k(i) * self.u(e)
    }
    fn axis(&self, e: Est) -> f32 {
        self.c(k::AXIS, e)
    }

    /// A single glyph, by its number.
    fn glyph(&mut self, g: u16, text: &str, size: f32) -> Rect {
        let s = size / self.m.upem;
        let av = self.m.advance(g);
        let [_, y0, _, y1] = self.m.bbox(g);
        let shape = Arc::new(Shape {
            text: text.into(),
            faces: vec![self.m.face.clone()],
            glyphs: vec![Glyph { id: g, x: 0., y: 0., advance: av / self.m.upem, byte: 0, face: 0 }],
            width: av / self.m.upem,
            rtl: false, look: Default::default(),
        });
        Rect {
            w: av * s,
            h: y1 * s,
            d: -y0 * s,
            ic: self.m.italic_correction(g) * s,
            accent: self.m.accent(g).map(|a| a * s),
            simple: true,
            marks: vec![],
            opener: false,
            cmds: vec![Command::Text { x: 0., y: 0., size, color: self.color, shape, rotation: 0. }],
        }
    }
    /// Text shaped with the math font (and others for what it lacks).
    fn run(&mut self, t: &str, e: Est) -> Rect {
        let size = self.size(e);
        let s = size / self.m.upem;
        let shape = self.f.shape_text(&self.m.face, t);
        let (mut h, mut d) = (0f32, 0f32);
        for g in &shape.glyphs {
            if g.face == 0 {
                let [_, y0, _, y1] = self.m.bbox(g.id);
                h = h.max(y1 * s + g.y * size);
                d = d.max(-y0 * s - g.y * size);
            } else if let Some(c) = shape.faces.get(g.face as usize) {
                h = h.max(c.ascent * 0.75 * size);
                d = d.max(c.descent * 0.5 * size);
            }
        }
        let last = shape.glyphs.last().filter(|g| g.face == 0);
        let one = shape.glyphs.len() == 1 && last.is_some();
        Rect {
            w: shape.width * size,
            h,
            d,
            ic: last.map_or(0., |g| self.m.italic_correction(g.id) * s),
            accent: last.filter(|_| one).and_then(|g| self.m.accent(g.id)).map(|a| a * s),
            simple: t.chars().count() == 1,
            marks: vec![],
            opener: false,
            cmds: vec![Command::Text { x: 0., y: 0., size, color: self.color, shape, rotation: 0. }],
        }
    }

    /// A delimiter or operator at least as tall as `height`.
    fn vertical(&mut self, c: char, height: f32, e: Est) -> (Rect, bool) {
        let size = self.size(e);
        let g = self.m.glyph(c);
        if g == 0 {
            return (self.run(&c.to_string(), e), false);
        }
        let t = c.to_string();
        let base = self.glyph(g, &t, size);
        if base.h + base.d >= height - 0.01 {
            return (base, false);
        }
        let s = size / self.m.upem;
        let Some(con) = self.m.vertical(g).cloned() else {
            // No variants: the whole glyph is scaled up.
            let k = (height / (base.h + base.d).max(0.1)).clamp(1., 5.);
            return (self.glyph(g, &t, size * k), true);
        };
        for (v, a) in &con.variants {
            if *a as f32 * s >= height {
                return (self.glyph(*v, &t, size), true);
            }
        }
        if !con.montage.is_empty() {
            return (self.assemble(&con.montage, height / s, &t, size, true), true);
        }
        let v = con.variants.last().map_or(g, |x| x.0);
        (self.glyph(v, &t, size), true)
    }
    /// A symbol at least as wide as `width`.
    fn horizontal(&mut self, c: char, width: f32, e: Est) -> Rect {
        let size = self.size(e);
        let g = self.m.glyph(c);
        if g == 0 {
            return self.run(&c.to_string(), e);
        }
        let t = c.to_string();
        let s = size / self.m.upem;
        let base = self.glyph(g, &t, size);
        if base.w >= width {
            return base;
        }
        let Some(con) = self.m.horizontal(g).cloned() else { return base };
        for (v, a) in &con.variants {
            if *a as f32 * s >= width {
                return self.glyph(*v, &t, size);
            }
        }
        if !con.montage.is_empty() {
            return self.assemble(&con.montage, width / s, &t, size, false);
        }
        let v = con.variants.last().map_or(g, |x| x.0);
        self.glyph(v, &t, size)
    }
    /// Joins parts until it measures `obj` (in font units).
    fn assemble(&mut self, parts: &[Part], obj: f32, text: &str, size: f32, vertical: bool) -> Rect {
        let min = self.m.overlap as f32;
        let mut list: Vec<Part> = vec![];
        let has_ext = parts.iter().any(|p| p.extensor);
        for rep in 0..=200 {
            list.clear();
            for p in parts {
                let n = if p.extensor { rep } else { 1 };
                list.extend(std::iter::repeat_n(*p, n));
            }
            let sum: f32 = list.iter().map(|p| p.advance as f32).sum();
            let n = list.len().max(1) as f32;
            if sum - (n - 1.) * min >= obj || !has_ext {
                break;
            }
        }
        if list.is_empty() {
            list.extend(parts.iter().copied());
        }
        let sum: f32 = list.iter().map(|p| p.advance as f32).sum();
        let n = list.len();
        let max_overlap = list.windows(2).map(|w| w[0].end.min(w[1].begin) as f32).fold(f32::INFINITY, f32::min);
        let overlap = if n > 1 { ((sum - obj) / (n - 1) as f32).clamp(min, max_overlap.max(min)) } else { 0. };
        let s = size / self.m.upem;
        let mut c = Rect::default();
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        let mut pos = 0.;
        let mut w = 0f32;
        for (i, p) in list.iter().enumerate() {
            let mut g = self.glyph(p.glyph, if i == 0 { text } else { "" }, size);
            let [x0, y0, x1, y1] = self.m.bbox(p.glyph);
            if vertical {
                lo = lo.min(pos + y0);
                hi = hi.max(pos + y1);
                w = w.max(g.w);
                c.put(std::mem::take(&mut g), 0., -pos * s);
            } else {
                lo = lo.min(pos + x0);
                hi = hi.max(pos + x1);
                c.h = c.h.max(g.h);
                c.d = c.d.max(g.d);
                c.put(std::mem::take(&mut g), pos * s, 0.);
            }
            pos += p.advance as f32 - overlap;
        }
        if vertical {
            c.w = w;
            c.h = hi * s;
            c.d = -lo * s;
        } else {
            c.w = (pos + overlap).max(hi) * s;
        }
        c
    }

    /// A sequence already turned into atoms, with its spacing.
    fn hlist(&mut self, mut v: Vec<Atom>, e: Est) -> Rect {
        // A binary operator with nothing on its left, or before a relation, is ordinary.
        let mut prev: Option<usize> = None;
        for i in 0..v.len() {
            let Atom::Rect(c, _) = &v[i] else { continue };
            let c = *c;
            let pc = prev.and_then(|p| if let Atom::Rect(x, _) = &v[p] { Some(*x) } else { None });
            if c == Class::Bin && pc.is_none_or(|p| matches!(p, Class::Bin | Class::Op | Class::Rel | Class::Open | Class::Punt)) {
                if let Atom::Rect(x, _) = &mut v[i] {
                    *x = Class::Ord;
                }
            }
            if matches!(c, Class::Rel | Class::Close | Class::Punt) && pc == Some(Class::Bin) {
                if let Some(Atom::Rect(x, _)) = prev.map(|p| &mut v[p]) {
                    *x = Class::Ord;
                }
            }
            prev = Some(i);
        }
        if let Some(Atom::Rect(x, _)) = prev.map(|p| &mut v[p]) {
            if *x == Class::Bin {
                *x = Class::Ord;
            }
        }
        let mu = self.size(e) / 18.;
        let mut r = Rect::default();
        let mut ant: Option<Class> = None;
        let only = v.len() == 1;
        let mut paste = false;
        for a in v {
            match a {
                Atom::Stub(w) => r.w += w,
                Atom::Tight => paste = true,
                Atom::Mark => r.marks.push(r.w),
                Atom::Rect(c, b) => {
                    if let Some(p) = ant.filter(|p| !std::mem::take(&mut paste) && !(*p == Class::Op && b.opener)) {
                        let s = space(p, c);
                        if s > 0 || s < 0 && e.large() {
                            r.w += s.unsigned_abs() as f32 * mu;
                        }
                    }
                    ant = Some(c);
                    r.h = r.h.max(b.h);
                    r.d = r.d.max(b.d);
                    r.ic = b.ic;
                    if only {
                        r.accent = b.accent.map(|a| a + r.w);
                        r.simple = b.simple;
                    }
                    let x = r.w;
                    r.w += b.w;
                    r.put(b, x, 0.);
                }
            }
        }
        r
    }
    fn row(&mut self, f: &Row, e: Est) -> Rect {
        let a = self.atoms(f, e);
        self.hlist(a, e)
    }
    fn atoms(&mut self, f: &Row, e: Est) -> Vec<Atom> {
        let mut v = vec![];
        self.depth += 1;
        if self.depth <= MAX_DEPTH {
            for x in f {
                self.elem(x, e, &mut v);
            }
        }
        self.depth -= 1;
        v
    }

    fn text(&mut self, t: &str, est: Style, e: Est, v: &mut Vec<Atom>) {
        if est.normal {
            let c = self.run(t, e);
            v.push(Atom::Rect(Class::Ord, c));
            return;
        }
        // An upright function name is an operator: thin space before its argument.
        if est.letter == Char::Upright && crate::syntax::is_function(t) {
            let c = self.run(t, e);
            v.push(Atom::Rect(Class::Op, c));
            return;
        }
        let cs: Vec<char> = t.chars().collect();
        let mut i = 0;
        while i < cs.len() {
            let c = cs[i];
            if c == '&' {
                v.push(Atom::Mark);
                i += 1;
                continue;
            }
            if c == ' ' || c == '\u{2009}' || c == '\u{a0}' {
                v.push(Atom::Stub(self.size(e) * if c == '\u{2009}' { 1. / 6. } else { 0.25 }));
                i += 1;
                continue;
            }
            let mut k = class(c);
            // A comma between digits is a decimal comma.
            if c == ',' && i > 0 && cs[i - 1].is_ascii_digit() && cs.get(i + 1).is_some_and(char::is_ascii_digit) {
                k = Class::Ord;
            }
            let mut j = i + 1;
            if k == Class::Ord {
                while j < cs.len() && class(cs[j]) == Class::Ord && !matches!(cs[j], ' ' | '\u{2009}' | '\u{a0}' | '&') || j < cs.len() && cs[j] == ',' && cs[j - 1].is_ascii_digit() && cs.get(j + 1).is_some_and(char::is_ascii_digit) {
                    j += 1;
                }
            }
            let s: String = cs[i..j].iter().map(|c| stylize(symbol(*c), est.letter, est.family)).collect();
            let bbox = if k == Class::Op && e.n == Level::D { self.large(s.chars().next().unwrap_or('∑'), e) } else { self.run(&s, e) };
            v.push(Atom::Rect(k, bbox));
            i = j;
        }
    }
    /// Large operator of a display formula, centred on the axis.
    fn large(&mut self, c: char, e: Est) -> Rect {
        let min = if e.n == Level::D { self.c(k::DISPLAY_OP_MIN, e) } else { 0. };
        let (mut b, _) = self.vertical(c, min, e);
        {
            let rise = (b.h - b.d) / 2. - self.axis(e);
            for o in &mut b.cmds {
                move_to(o, 0., rise);
            }
            b.h -= rise;
            b.d += rise;
        }
        b.simple = false;
        b
    }
    fn elem(&mut self, x: &Elem, e: Est, v: &mut Vec<Atom>) {
        match x {
            Elem::Text(t, est) => self.text(t, *est, e, v),
            Elem::Frac { num, den, kind } => {
                if *kind == FracKind::Linear {
                    let a = self.row(num, e);
                    v.push(Atom::Rect(Class::Ord, a));
                    let b = self.run("/", e);
                    v.push(Atom::Rect(Class::Ord, b));
                    let c = self.row(den, e);
                    v.push(Atom::Rect(Class::Ord, c));
                    return;
                }
                let c = self.fraction(num, den, *kind, e);
                v.push(Atom::Rect(Class::Ord, c));
            }
            Elem::Indices { base, sub, sup } => {
                let mut a = self.atoms(base, e);
                let (k, b) = match (a.len(), a.pop()) {
                    (1, Some(Atom::Rect(k, b))) => (k, b),
                    (_, x) => {
                        a.extend(x);
                        let mut b = self.hlist(a, e);
                        b.simple = false;
                        (Class::Ord, b)
                    }
                };
                let c = self.indices(b, sub.as_ref(), sup.as_ref(), e, false);
                v.push(Atom::Rect(k, c));
            }
            Elem::Previous { base, sub, sup } => {
                let c = self.previous(base, sub, sup, e);
                v.push(Atom::Rect(Class::Ord, c));
            }
            Elem::Root { degree, base } => {
                let c = self.root(degree.as_ref(), base, e);
                v.push(Atom::Rect(Class::Ord, c));
            }
            Elem::Nary { op, sub, sup, base, limits, .. } => {
                let o = self.large(*op, e);
                let below = *limits == Limits::Below && e.n == Level::D;
                let c = if below { self.limits(o, sub.as_ref(), sup.as_ref(), e) } else { self.indices(o, sub.as_ref(), sup.as_ref(), e, true) };
                v.push(Atom::Rect(Class::Op, c));
                v.extend(self.atoms(base, e));
            }
            Elem::Delim { opener, closes, sep, parts, grows } => {
                let c = self.delim(opener, closes, sep, parts, *grows, e);
                v.push(Atom::Rect(Class::Ord, c));
            }
            Elem::Matrix(m) => {
                let c = self.matrix(m, e);
                v.push(Atom::Rect(Class::Ord, c));
            }
            Elem::Equations(f) => {
                let c = self.equations(f, e);
                v.push(Atom::Rect(Class::Ord, c));
            }
            Elem::Function { name, arg } => {
                let n = self.row(name, e);
                v.push(Atom::Rect(Class::Op, n));
                let a = self.atoms(arg, e);
                // `sen(x)` goes tight; `sen x`, with a thin space.
                if matches!(arg.first(), Some(Elem::Delim { .. })) {
                    v.push(Atom::Tight);
                }
                v.extend(a);
            }
            Elem::Accent { chr, base } => {
                let c = self.accent(*chr, base, e);
                v.push(Atom::Rect(Class::Ord, c));
            }
            Elem::Bar { top, base } => {
                let b = self.row(base, e.tighten());
                let c = self.bar(b, *top, e);
                v.push(Atom::Rect(Class::Ord, c));
            }
            Elem::Brace { chr, top, base } => {
                let c = self.brace(*chr, *top, base, e);
                v.push(Atom::Rect(Class::Ord, c));
            }
            Elem::Limit { base, lim, bottom } => {
                let b = self.row(base, e);
                let (sub, sup) = if *bottom { (Some(lim), None) } else { (None, Some(lim)) };
                let c = self.limits(b, sub, sup, e);
                v.push(Atom::Rect(Class::Ord, c));
            }
            Elem::Rect { base, border } => {
                let mut b = self.row(base, e);
                if *border {
                    let p = self.size(e) * 0.15;
                    let g = self.c(k::FRACTION_RULE, e).max(0.3);
                    let mut c = Rect { w: b.w + 2. * p, h: b.h + p, d: b.d + p, ..Default::default() };
                    let (x0, y0, x1, y1) = (g / 2., -(b.h + p) + g / 2., b.w + 2. * p - g / 2., b.d + p - g / 2.);
                    c.cmds.extend(render::frame(x0, y0, x1 - x0, y1 - y0, g, self.color));
                    c.put(std::mem::take(&mut b), p, 0.);
                    b = c;
                }
                v.push(Atom::Rect(Class::Ord, b));
            }
            Elem::Phantom(base) => {
                let mut b = self.row(base, e);
                b.cmds.clear();
                v.push(Atom::Rect(Class::Ord, b));
            }
        }
    }

    fn fraction(&mut self, num: &Row, den: &Row, kind: FracKind, e: Est) -> Rect {
        let d_ = e.n == Level::D;
        let n = self.row(num, e.num());
        let d = self.row(den, e.den());
        let axis = self.axis(e);
        if kind == FracKind::Skewed {
            let hg = self.c(k::SKEWED_GAP_H, e);
            let vg = self.c(k::SKEWED_GAP_V, e);
            let (rule, _) = self.vertical('⁄', 0., e);
            let rise = axis + vg / 2. + n.d;
            let down = d.h - axis + vg / 2.;
            let mut c = Rect { w: n.w + hg + d.w, h: (rise + n.h).max(rule.h), d: (down + d.d).max(rule.d), ..Default::default() };
            let rw = rule.w;
            c.put(n.clone(), 0., -rise);
            c.put(rule, n.w + (hg - rw) / 2., 0.);
            c.put(d, n.w + hg, down);
            return c;
        }
        let (mut rise, mut down);
        let mut rule = 0.;
        if kind == FracKind::Bar {
            rule = self.c(k::FRACTION_RULE, e).max(0.25);
            rise = self.c(if d_ { k::NUM_SHIFT_UP_D } else { k::NUM_SHIFT_UP }, e);
            down = self.c(if d_ { k::DEN_SHIFT_DOWN_D } else { k::DEN_SHIFT_DOWN }, e);
            let gn = self.c(if d_ { k::NUM_GAP_D } else { k::NUM_GAP }, e);
            let gd = self.c(if d_ { k::DEN_GAP_D } else { k::DEN_GAP }, e);
            rise = rise.max(axis + rule / 2. + gn + n.d);
            down = down.max(gd + rule / 2. - axis + d.h);
        } else {
            rise = self.c(if d_ { k::STACK_TOP_D } else { k::STACK_TOP }, e);
            down = self.c(if d_ { k::STACK_BOTTOM_D } else { k::STACK_BOTTOM }, e);
            let g = self.c(if d_ { k::STACK_GAP_D } else { k::STACK_GAP }, e);
            let any = (rise - n.d) - (d.h - down);
            if any < g {
                rise += (g - any) / 2.;
                down += (g - any) / 2.;
            }
        }
        let margin = self.size(e) * 0.1;
        let w = n.w.max(d.w) + 2. * margin;
        let mut c = Rect { w, h: rise + n.h, d: down + d.d, ..Default::default() };
        if rule > 0. {
            c.cmds.push(Command::Rect { x: margin * 0.6, y: -(axis + rule / 2.), w: w - 1.2 * margin, h: rule, color: self.color });
        }
        let (nw, dw) = (n.w, d.w);
        c.put(n, (w - nw) / 2., -rise);
        c.put(d, (w - dw) / 2., down);
        c
    }

    /// Scripts to the right of `b`. `op`: the base is a large operator.
    fn indices(&mut self, b: Rect, sub: Option<&Row>, sup: Option<&Row>, e: Est, op: bool) -> Rect {
        if sub.is_none() && sup.is_none() {
            return b;
        }
        let sp = sup.map(|f| self.row(f, e.sup()));
        let sb = sub.map(|f| self.row(f, e.sub()));
        let (mut u, mut v) = (0f32, 0f32);
        if let Some(p) = &sp {
            u = self.c(if e.cramped { k::SUP_SHIFT_UP_CRAMPED } else { k::SUP_SHIFT_UP }, e).max(p.d + self.c(k::SUP_BOTTOM_MIN, e));
            if !b.simple {
                u = u.max(b.h - self.c(k::SUP_DROP_MAX, e.sup()));
            }
        }
        if let Some(s) = &sb {
            v = self.c(k::SUB_SHIFT_DOWN, e).max(s.h - self.c(k::SUB_TOP_MAX, e));
            if !b.simple {
                v = v.max(b.d + self.c(k::SUB_DROP_MIN, e.sub()));
            }
        }
        if let (Some(p), Some(s)) = (&sp, &sb) {
            let stub = (u - p.d) - (s.h - v);
            let min = self.c(k::SUBSUP_GAP_MIN, e);
            if stub < min {
                v += min - stub;
                let k = self.c(k::SUP_BOTTOM_MAX_WITH_SUB, e) - (u - p.d);
                if k > 0. {
                    u += k;
                    v -= k;
                }
            }
        }
        let (xp, xs) = if op { (b.w, b.w - b.ic) } else { (b.w + b.ic, b.w) };
        let following = self.c(k::SPACE_AFTER_SCRIPT, e);
        let mut c = Rect { w: b.w, h: b.h, d: b.d, ..Default::default() };
        if let Some(p) = sp {
            c.w = c.w.max(xp + p.w);
            c.h = c.h.max(u + p.h);
            c.put(p, xp, -u);
        }
        if let Some(s) = sb {
            c.w = c.w.max(xs + s.w);
            c.d = c.d.max(v + s.d);
            c.put(s, xs, v);
        }
        c.w += following;
        c.put(b, 0., 0.);
        c
    }
    fn previous(&mut self, base: &Row, sub: &Row, sup: &Row, e: Est) -> Rect {
        let b = self.row(base, e);
        let p = self.row(sup, e.sup());
        let s = self.row(sub, e.sub());
        let u = self.c(if e.cramped { k::SUP_SHIFT_UP_CRAMPED } else { k::SUP_SHIFT_UP }, e).max(p.d + self.c(k::SUP_BOTTOM_MIN, e));
        let mut v = self.c(k::SUB_SHIFT_DOWN, e).max(s.h - self.c(k::SUB_TOP_MAX, e));
        let stub = (u - p.d) - (s.h - v);
        let min = self.c(k::SUBSUP_GAP_MIN, e);
        if stub < min && !sup.is_empty() && !sub.is_empty() {
            v += min - stub;
        }
        let width = p.w.max(s.w) + self.c(k::SPACE_AFTER_SCRIPT, e);
        let mut c = Rect { w: width + b.w, h: b.h.max(u + p.h), d: b.d.max(v + s.d), ..Default::default() };
        let (pw, sw) = (p.w, s.w);
        c.put(p, width - pw, -u);
        c.put(s, width - sw, v);
        c.put(b, width, 0.);
        c
    }
    /// Limits above and below, centred.
    fn limits(&mut self, b: Rect, sub: Option<&Row>, sup: Option<&Row>, e: Est) -> Rect {
        let sp = sup.map(|f| self.row(f, e.sup()));
        let sb = sub.map(|f| self.row(f, e.sub()));
        let w = b.w.max(sp.as_ref().map_or(0., |x| x.w)).max(sb.as_ref().map_or(0., |x| x.w));
        let mut c = Rect { w, h: b.h, d: b.d, ..Default::default() };
        let ic = b.ic;
        if let Some(p) = sp {
            let u = b.h + self.c(k::UPPER_LIMIT_RISE, e).max(self.c(k::UPPER_LIMIT_GAP, e) + p.d);
            c.h = u + p.h;
            let pw = p.w;
            c.put(p, (w - pw) / 2. + ic / 2., -u);
        }
        if let Some(s) = sb {
            let v = b.d + self.c(k::LOWER_LIMIT_DROP, e).max(self.c(k::LOWER_LIMIT_GAP, e) + s.h);
            c.d = v + s.d;
            let sw = s.w;
            c.put(s, (w - sw) / 2. - ic / 2., v);
        }
        let bw = b.w;
        c.put(b, (w - bw) / 2., 0.);
        c
    }
    fn root(&mut self, degree: Option<&Row>, base: &Row, e: Est) -> Rect {
        let b = self.row(base, e.tighten());
        let rule = self.c(k::RADICAL_RULE, e).max(0.25);
        let mut stub = self.c(if e.n == Level::D { k::RADICAL_GAP_D } else { k::RADICAL_GAP }, e);
        let extra = self.c(k::RADICAL_EXTRA, e);
        let obj = b.h + b.d + stub + rule;
        let (mut r, _) = self.vertical('√', obj, e);
        let height = r.h + r.d;
        if height > obj {
            stub += (height - obj) / 2.;
        }
        let cap = b.h + stub + rule;
        // The symbol is raised until its tip touches the bar.
        let rise = cap - r.h;
        for o in &mut r.cmds {
            move_to(o, 0., -rise);
        }
        let background = height - cap;
        let mut x = 0.;
        let mut c = Rect::default();
        if let Some(g) = degree.filter(|g| !g.is_empty()) {
            let dg = self.row(g, Est { n: Level::SS, cramped: true });
            let before = self.c(k::RADICAL_KERN_BEFORE_DEGREE, e);
            let following = self.c(k::RADICAL_KERN_AFTER_DEGREE, e);
            let degree_rise = self.m.k(k::RADICAL_DEGREE_RISE) / 100. * height - background;
            c.h = c.h.max(degree_rise + dg.h);
            let w = dg.w;
            c.put(dg, before, -degree_rise);
            x = (before + w + following).max(0.);
        }
        let rw = r.w;
        c.put(r, x, 0.);
        x += rw;
        c.cmds.push(Command::Rect { x: x - rule * 0.1, y: -cap, w: b.w + rule * 0.1, h: rule, color: self.color });
        c.w = x + b.w;
        c.h = c.h.max(cap + extra);
        c.d = b.d.max(background);
        c.put(b, x, 0.);
        c
    }
    fn delim(&mut self, opener: &str, closes: &str, sep: &str, parts: &[Row], grows: bool, e: Est) -> Rect {
        let bboxes: Vec<Rect> = parts.iter().map(|p| self.row(p, e)).collect();
        let (h, d) = bboxes.iter().fold((0f32, 0f32), |a, c| (a.0.max(c.h), a.1.max(c.d)));
        let axis = self.axis(e);
        let obj = if grows {
            let delta = (h - axis).max(d + axis);
            (2. * delta * 0.901).max(2. * delta - 0.5 * self.size(e))
        } else {
            0.
        };
        let symbol = |s: &str, m: &mut Self| -> Option<Rect> {
            let c = s.chars().next()?;
            let (mut g, grown) = m.vertical(c, obj, e);
            if grown {
                let down = (g.h - g.d) / 2. - axis;
                for o in &mut g.cmds {
                    move_to(o, 0., down);
                }
                g.h -= down;
                g.d += down;
            }
            Some(g)
        };
        let mut r = Rect::default();
        let empty = self.size(e) * 0.12;
        let set = |r: &mut Rect, g: Option<Rect>, empty_w: f32| match g {
            Some(g) => {
                r.h = r.h.max(g.h);
                r.d = r.d.max(g.d);
                let x = r.w;
                r.w += g.w;
                r.put(g, x, 0.);
            }
            None => r.w += empty_w,
        };
        let a = symbol(opener, self);
        set(&mut r, a, empty);
        let n = bboxes.len();
        for (i, c) in bboxes.into_iter().enumerate() {
            if i > 0 {
                let s = symbol(sep, self);
                set(&mut r, s, 0.);
            }
            set(&mut r, Some(c), 0.);
        }
        if n == 0 {
            r.w += empty;
        }
        let z = symbol(closes, self);
        set(&mut r, z, empty);
        r.opener = !opener.is_empty();
        r
    }
    fn matrix(&mut self, m: &[Vec<Row>], e: Est) -> Rect {
        let est = if e.n == Level::D { Est { n: Level::T, ..e } } else { e };
        let cells: Vec<Vec<Rect>> = m.iter().take(200).map(|f| f.iter().take(100).map(|c| self.row(c, est)).collect()).collect();
        let t = self.size(e);
        let cols = cells.iter().map(Vec::len).max().unwrap_or(0);
        let mut widths = vec![0f32; cols];
        for f in &cells {
            for (i, c) in f.iter().enumerate() {
                widths[i] = widths[i].max(c.w);
            }
        }
        let rows: Vec<(f32, f32)> = cells.iter().map(|f| f.iter().fold((0.7 * t, 0.3 * t), |a, c| (a.0.max(c.h), a.1.max(c.d)))).collect();
        let row_gap = 0.2 * t;
        let col_gap = 0.8 * t;
        let height: f32 = rows.iter().map(|f| f.0 + f.1).sum::<f32>() + row_gap * rows.len().saturating_sub(1) as f32;
        let width: f32 = widths.iter().sum::<f32>() + col_gap * cols.saturating_sub(1) as f32;
        let axis = self.axis(e);
        let top = height / 2. + axis;
        let mut r = Rect { w: width, h: top, d: height - top, ..Default::default() };
        let mut y = -top;
        for (f, (fh, fd)) in cells.into_iter().zip(&rows) {
            y += fh;
            let mut x = 0.;
            for (i, c) in f.into_iter().enumerate() {
                let w = c.w;
                r.put(c, x + (widths[i] - w) / 2., y);
                x += widths[i] + col_gap;
            }
            y += fd + row_gap;
        }
        r
    }
    fn equations(&mut self, v: &[Row], e: Est) -> Rect {
        // Rows are aligned at their first `&`; those without one are centred.
        let rows: Vec<Rect> = v.iter().take(500).map(|f| self.row(f, e)).collect();
        let left = rows.iter().filter_map(|c| c.marks.first().copied()).fold(0f32, f32::max);
        let right = rows.iter().filter_map(|c| c.marks.first().map(|m| c.w - m)).fold(0f32, f32::max);
        let width = rows.iter().map(|c| c.w).fold(left + right, f32::max);
        let t = self.size(e);
        let between = 0.25 * t;
        let sizes: Vec<(f32, f32)> = rows.iter().map(|c| (c.h.max(0.75 * t), c.d.max(0.3 * t))).collect();
        let height: f32 = sizes.iter().map(|f| f.0 + f.1).sum::<f32>() + between * sizes.len().saturating_sub(1) as f32;
        let top = height / 2. + self.axis(e);
        let mut r = Rect { w: width, h: top, d: height - top, ..Default::default() };
        let mut y = -top;
        for (c, (fh, fd)) in rows.into_iter().zip(&sizes) {
            y += fh;
            let x = match c.marks.first() {
                Some(m) => left - m,
                None => (width - c.w) / 2.,
            };
            r.put(c, x, y);
            y += fd + between;
        }
        r
    }
    fn accent(&mut self, chr: char, base: &Row, e: Est) -> Rect {
        let b = self.row(base, e.tighten());
        let c = merger(chr);
        let g = self.m.glyph(c);
        if g == 0 {
            // Without the accent in the font: a bar, which is the most common.
            return self.bar(b, true, e);
        }
        let s = self.u(e);
        let glyph_width = {
            let [x0, _, x1, _] = self.m.bbox(g);
            (x1 - x0) * s
        };
        let mut a = if b.w > glyph_width * 1.4 && !b.simple { self.horizontal(c, b.w, e) } else { self.glyph(g, &c.to_string(), self.size(e)) };
        // The accent sits where the font says; otherwise, at the centre.
        let id = match a.cmds.first() {
            Some(Command::Text { shape, .. }) => shape.glyphs.first().map_or(g, |x| x.id),
            _ => g,
        };
        let [x0, _, x1, y1] = self.m.bbox(id);
        let accent_x = self.m.accent(id).map_or((x0 + x1) / 2. * s, |v| v * s);
        let accent_x = if a.cmds.len() > 1 { a.w / 2. } else { accent_x };
        let base_accent_x = b.accent.unwrap_or(b.w / 2. + if b.simple { b.ic / 2. } else { 0. });
        let rise = (b.h - self.c(k::ACCENT_BASE_HEIGHT, e)).max(0.);
        let height = if a.cmds.len() > 1 { a.h } else { y1 * s };
        let mut r = Rect { w: b.w, h: b.h.max(rise + height), d: b.d, ic: b.ic, simple: false, ..Default::default() };
        for o in &mut a.cmds {
            move_to(o, base_accent_x - accent_x, -rise);
        }
        r.cmds.append(&mut a.cmds);
        r.put(b, 0., 0.);
        r
    }
    fn bar(&mut self, b: Rect, top: bool, e: Est) -> Rect {
        let mut c = Rect { w: b.w, h: b.h, d: b.d, ic: b.ic, ..Default::default() };
        if top {
            let stub = self.c(k::OVERBAR_GAP, e);
            let g = self.c(k::OVERBAR_RULE, e).max(0.25);
            c.cmds.push(Command::Rect { x: 0., y: -(b.h + stub + g), w: b.w, h: g, color: self.color });
            c.h = b.h + stub + g + self.c(k::OVERBAR_EXTRA, e);
        } else {
            let stub = self.c(k::UNDERBAR_GAP, e);
            let g = self.c(k::UNDERBAR_RULE, e).max(0.25);
            c.cmds.push(Command::Rect { x: 0., y: b.d + stub, w: b.w, h: g, color: self.color });
            c.d = b.d + stub + g + self.c(k::UNDERBAR_EXTRA, e);
        }
        c.put(b, 0., 0.);
        c
    }
    fn brace(&mut self, chr: char, top: bool, base: &Row, e: Est) -> Rect {
        let b = self.row(base, e);
        let l = self.horizontal(chr, b.w, e);
        let stub = self.size(e) * 0.1;
        let mut c = Rect { w: b.w.max(l.w), h: b.h, d: b.d, ..Default::default() };
        let (bw, lw) = (b.w, l.w);
        let w = c.w;
        if top {
            let y = b.h + stub + l.d;
            c.h = y + l.h;
            c.put(l, (w - lw) / 2., -y);
        } else {
            let y = b.d + stub + l.h;
            c.d = y + l.d;
            c.put(l, (w - lw) / 2., y);
        }
        c.put(b, (w - bw) / 2., 0.);
        c
    }
}

type Key = (u64, u32, u32, bool);
static CACHE: Mutex<Option<HashMap<Key, Arc<Drawn>>>> = Mutex::new(None);

/// Lays out an equation with `size`-point text. The result is cached: it is only redone if it changes.
pub fn layout(ec: &Equation, size: f32, color: Color, f: &mut Fonts) -> Arc<Drawn> {
    let size = match ec.half_points {
        Some(m) => m as f32 / 2.,
        None => size,
    }
    .clamp(1., 400.);
    let key = (ec.key(), size.to_bits(), color, ec.block);
    if let Some(d) = CACHE.lock().ok().and_then(|m| m.as_ref()?.get(&key).cloned()) {
        return d;
    }
    let m = font(f);
    let mut mq = M { f, m: &m, size, color, depth: 0 };
    let e = Est { n: if ec.block { Level::D } else { Level::T }, cramped: false };
    let c = mq.row(&ec.root, e);
    let d = Arc::new(Drawn { width: c.w.max(0.), height: c.h.max(0.), depth: c.d.max(0.), commands: c.cmds });
    if let Ok(mut g) = CACHE.lock() {
        let m = g.get_or_insert_with(HashMap::new);
        if m.len() > 5000 {
            m.clear();
        }
        m.insert(key, d.clone());
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax;

    fn make(s: &str, block: bool) -> Arc<Drawn> {
        let mut f = Fonts::default();
        layout(&Equation::fresh(syntax::read(s), block), 12., 0, &mut f)
    }
    #[test]
    fn sane_metrics() {
        let x = make("x", false);
        assert!(x.width > 3. && x.width < 12., "{x:?}");
        let fr = make("{a} over {b}", false);
        assert!(fr.height > x.height && fr.depth > x.depth);
        // In display mode, larger.
        let fd = make("{a} over {b}", true);
        assert!(fd.height > fr.height);
        let s = make("sum from{i=1} to{n} i", true);
        assert!(s.height > 15. && s.depth > 8., "{} {}", s.height, s.depth);
        let p = make("left( {a} over {b} right)", true);
        assert!(p.height >= fd.height, "{} {}", p.height, fd.height);
        let r = make("sqrt{x^2 + 1}", false);
        assert!(r.height > x.height);
        // Space around the equals sign.
        let a = make("a=b", false);
        let b = make("ab", false);
        assert!(a.width > b.width + 3.);
    }
    #[test]
    fn everything_read_is_drawn() {
        for s in [
            "matrix{a # b ## c # d}",
            "stack{x &= 1 # y + 2 &= 3}",
            "nroot{3}{x}",
            "hat a + widehat{abc} + vec v + overline{z} + underline w",
            "{a + b} overbrace {n} + {c} underbrace {m}",
            "lim from{n toward infinity} x_n",
            "x lsub 1 lsup 2",
            "binom n k + a wideslash b",
            "int from 0 to 1 f(x) dx + iint + lint",
            "left lbrace matrix{1 # x ## 0 # y} right none",
            "abs{x} + norm{v} + left langle a mline b right rangle",
            "\"texto\" bold x font sans y setR phantom{q}",
            "sin x + cos(x) + func max {a, b}",
        ] {
            let d = make(s, true);
            assert!(d.width > 0. && !d.commands.is_empty(), "{s}");
            assert!(d.commands.iter().all(|o| match o {
                Command::Text { x, y, .. } => x.is_finite() && y.is_finite(),
                Command::Rect { x, y, w, h, .. } => x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite(),
                _ => true,
            }), "{s}");
        }
    }
    #[test]
    fn cache_returns_the_same() {
        let a = make("x^2 + y^2", false);
        let b = make("x^2 + y^2", false);
        assert!(Arc::ptr_eq(&a, &b));
    }
    #[test]
    fn grows_as_needed() {
        // A parenthesis around a tall matrix is assembled from parts.
        let d = make("left( matrix{1 ## 2 ## 3 ## 4 ## 5 ## 6} right)", true);
        assert!(d.height + d.depth > 60., "{} {}", d.height, d.depth);
    }
}

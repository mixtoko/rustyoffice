//! Diagrams made from a list of texts with levels: a list, a process, a cycle, a hierarchy, a
//! pyramid, a timeline, a matrix, a Venn diagram or a funnel. What comes out is a group of ordinary shapes with the colours of the theme, so any
//! program shows it as it is; the names of the shapes say how to take the list out of them again.
use crate::connector::{route, ConnectorKind, Xf};
use crate::theme::Theme;
use crate::tree::{escape, Elem};
use crate::light_sort::LightSort as _;
use std::fmt::Write as _;

mod more;

pub const MAX_ITEMS: usize = 60;
pub const MAX_LEVELS: u8 = 5;
/// Letters of each text.
pub const MAX_TEXT: usize = 500;
/// The letters of the text that says what there is in it.
const MAX_SAID: usize = 1000;
/// What the names of its shapes begin with, in any language.
const MARK: &str = "Diagram";
/// The spaces that a level is in a written list.
pub const STEP: &str = "    ";
const LINE: f32 = 1.2;
const SIZES: [f32; 25] = [40., 36., 32., 28., 26., 24., 22., 20., 18., 16., 14., 13., 12., 11., 10., 9., 8., 7., 6., 5., 4., 3., 2., 1.5, 1.];
const SMALLEST: f32 = 1.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    List,
    Process,
    Cycle,
    Hierarchy,
    Pyramid,
    Timeline,
    Matrix,
    Venn,
    Funnel,
}
impl Kind {
    pub const ALL: [Kind; 9] = [Kind::List, Kind::Process, Kind::Cycle, Kind::Hierarchy, Kind::Pyramid, Kind::Timeline, Kind::Matrix, Kind::Venn, Kind::Funnel];
    /// As the names of the shapes have it.
    fn code(self) -> &'static str {
        ["list", "process", "cycle", "hierarchy", "pyramid", "timeline", "matrix", "venn", "funnel"][self as usize]
    }
    /// What the group is called, in Spanish.
    pub fn title(self) -> &'static str {
        ["Diagrama de lista", "Diagrama de proceso", "Diagrama de ciclo", "Organigrama", "Diagrama de pirámide", "Diagrama de cronología", "Diagrama de matriz", "Diagrama de Venn", "Diagrama de embudo"][self as usize]
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Item {
    pub level: u8,
    pub text: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Diagram {
    pub kind: Kind,
    pub items: Vec<Item>,
}

/// The texts of a list with a line for each, the empty ones left out. No level is skipped.
pub fn from_lines(s: &str) -> Vec<Item> {
    let items = s.lines().filter(|l| !l.trim().is_empty()).map(|l| {
        let (mut spaces, mut level) = (0, 0u8);
        for c in l.chars() {
            match c {
                '\t' => (level, spaces) = (level.saturating_add(1), 0),
                ' ' | '\u{a0}' => {
                    spaces += 1;
                    if spaces == STEP.len() {
                        (level, spaces) = (level.saturating_add(1), 0);
                    }
                }
                _ => break,
            }
        }
        Item { level, text: l.trim().into() }
    });
    in_order(items.collect())
}
pub fn to_lines(items: &[Item]) -> String {
    items.iter().map(|i| STEP.repeat(i.level as usize) + &i.text).collect::<Vec<_>>().join("\n")
}
/// Each one at most a level under the one before.
pub fn in_order(mut items: Vec<Item>) -> Vec<Item> {
    let mut most = 0;
    for i in &mut items {
        i.level = i.level.min(most).min(MAX_LEVELS - 1);
        most = i.level + 1;
    }
    items
}

/// How wide a text is with a size of 1, and with bold letters.
pub type Measure<'a> = &'a mut dyn FnMut(&str, bool) -> f32;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Look {
    /// The first colour of the theme.
    Solid,
    /// The same one, faint.
    Soft,
    /// The same one, with what is behind seen through it.
    Through,
    /// Only letters, for one of those.
    Bare,
    /// Only letters, over the first colour.
    On,
}
#[derive(Clone, Debug)]
struct Part {
    bbox: [f32; 4],
    preset: &'static str,
    adjust: Option<i64>,
    look: Look,
    /// The items in it.
    items: Vec<usize>,
    left: bool,
    /// Upside down.
    turned: bool,
}
impl Part {
    fn new(bbox: [f32; 4], look: Look, items: Vec<usize>) -> Part {
        Part { bbox, preset: "roundRect", adjust: Some(10_000), look, left: items.len() > 1, items, turned: false }
    }
    /// The room for its text: its width and its height, without the margins.
    fn room(&self) -> (f32, f32) {
        let [_, _, w, h] = self.bbox;
        let side = w.min(h);
        let adjust = self.adjust.unwrap_or(0) as f32 / 100_000. * side;
        let (w, h) = match self.preset {
            "triangle" => (w / 2., h / 2.),
            "trapezoid" => (w - 4. / 3. * adjust, h * (1. - 2. / 3. * adjust / w.max(1.))),
            _ => (w - 0.586 * adjust, h - 0.586 * adjust),
        };
        let [x, y] = self.margins();
        (w - 2. * x, h - 2. * y)
    }
    fn margins(&self) -> [f32; 2] {
        let [_, _, w, h] = self.bbox;
        if self.preset == "triangle" { [0., 0.] } else { [(w * 0.04).min(7.2), (h * 0.04).min(3.6)] }
    }
}
struct Link {
    from: (usize, u8),
    to: (usize, u8),
    kind: ConnectorKind,
    arrow: bool,
}
#[derive(Default)]
struct Plan {
    parts: Vec<Part>,
    links: Vec<Link>,
}
/// The words of a text and the width of each.
struct Words {
    v: Vec<f32>,
    space: f32,
}
impl Words {
    fn of(s: &str, bold: bool, m: Measure) -> Words {
        // Those that are written without spaces are cut anywhere.
        let loose = |c: char| c as u32 >= 0x2E80;
        let mut v = vec![];
        for w in s.split_whitespace() {
            if w.contains(loose) {
                v.extend(w.chars().map(|c| m(c.encode_utf8(&mut [0; 4]), bold)));
            } else {
                v.push(m(w, bold));
            }
        }
        Words { v, space: m("n n", bold) - m("nn", bold) }
    }
    /// The lines it takes, or `None` if a word does not fit in one and it is not to be cut.
    fn lines(&self, size: f32, width: f32) -> Option<f32> {
        let (mut lines, mut x) = (1f32, 0f32);
        for w in &self.v {
            let w = w * size;
            if x > 0. && x + self.space * size + w > width {
                lines += 1.;
                x = 0.;
            }
            if w > width {
                if size > 6. {
                    return None;
                }
                lines += (w / width.max(0.1)).floor();
            }
            x += w + if x > 0. { self.space * size } else { 0. };
        }
        Some(lines)
    }
}
/// The letters of what is under a first level, in proportion to its own.
fn smaller(size: f32) -> f32 {
    (size * 0.8 * 2.).round().max(2.) / 2.
}

impl Diagram {
    /// Why it cannot be drawn.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.items.is_empty() {
            return Err("escribe al menos un texto");
        }
        if self.items.len() > MAX_ITEMS {
            return Err("un diagrama tiene como mucho 60 textos");
        }
        if self.items.iter().any(|i| i.text.chars().count() > MAX_TEXT) {
            return Err("cada texto tiene como mucho 500 letras");
        }
        Ok(())
    }
    /// Its texts one after another, for those who do not see it.
    pub fn said(&self) -> String {
        let mut o = String::new();
        for i in &self.items {
            if !o.is_empty() {
                o += "; ";
            }
            o += &i.text;
        }
        if o.chars().count() > MAX_SAID {
            o = o.chars().take(MAX_SAID - 1).collect::<String>() + "…";
        }
        o
    }
    /// The first items of the ones at the top, each with what is under it.
    fn blocks(&self) -> Vec<std::ops::Range<usize>> {
        let mut starts: Vec<usize> = (0..self.items.len()).filter(|k| *k == 0 || self.items[*k].level == 0).collect();
        starts.push(self.items.len());
        starts.windows(2).map(|w| w[0]..w[1]).collect()
    }
    /// Lays it out in a box of this size, with letters no larger than `most`.
    pub fn lay_out(&self, (w, h): (f32, f32), most: f32, m: Measure) -> Drawn<'_> {
        let words: Vec<Words> = self.items.iter().map(|i| Words::of(&i.text, i.level == 0, m)).collect();
        let (w, h) = (w.clamp(20., 20_000.), h.clamp(20., 20_000.));
        let plans = match self.kind {
            Kind::List => self.list(w, h),
            Kind::Process => self.process(w, h),
            Kind::Cycle => self.cycle(w, h),
            Kind::Hierarchy => self.hierarchy(w, h),
            Kind::Pyramid => self.pyramid(w, h),
            Kind::Timeline => self.timeline(w, h),
            Kind::Matrix => self.matrix(w, h),
            Kind::Venn => self.venn(w, h),
            Kind::Funnel => self.funnel(w, h),
        };
        let mut best: Option<(f32, Plan)> = None;
        // The first one that is read well, or the one that is read best.
        for p in plans {
            let l = self.letter(&p, &words, most);
            if best.as_ref().is_none_or(|b| l > b.0) {
                best = Some((l, p));
            }
            if l >= most * 0.6 {
                break;
            }
        }
        let (letter, plan) = best.unwrap_or_default();
        Drawn { diagram: self, plan, letter, size: (w, h) }
    }
    /// The largest letters all its texts fit with; 0 if none does.
    fn letter(&self, p: &Plan, words: &[Words], most: f32) -> f32 {
        let fits = |size: &f32| {
            p.parts.iter().filter(|p| !p.items.is_empty()).all(|part| {
                let (w, h) = part.room();
                let mut y = 0.;
                for (n, k) in part.items.iter().enumerate() {
                    let level = self.items[*k].level;
                    let s = if level == 0 || self.kind == Kind::Hierarchy { *size } else { smaller(*size) };
                    let Some(lines) = words[*k].lines(s, (w - indent(part, level, s)) * 0.95) else { return false };
                    y += lines * LINE * s + if n > 0 { s * 0.25 } else { 0. };
                }
                y <= h
            })
        };
        SIZES.iter().filter(|s| **s <= most.max(SMALLEST)).copied().find(|s| fits(s)).unwrap_or(0.)
    }

    fn list(&self, w: f32, h: f32) -> Vec<Plan> {
        let blocks = self.blocks();
        let n = blocks.len();
        let under = blocks.iter().any(|b| b.len() > 1);
        if under {
            // As tall as what it has.
            let weights: Vec<f32> = blocks.iter().map(|b| (b.len() as f32 - 1.).max(1.).powf(0.8)).collect();
            let gap = (h / n as f32 * 0.12).min(10.);
            let all = weights.iter().sum::<f32>();
            // One or two rows do not take it all.
            let unit = ((h - gap * (n - 1) as f32) / all).min(h * 0.42);
            let top = (h - unit * all - gap * (n - 1) as f32) / 2.;
            return [0.3f32, 0.4, 0.2].iter().map(|part| {
                let (mut p, mut y) = (Plan::default(), top);
                let head = w * part;
                for (b, k) in blocks.iter().zip(&weights) {
                    let high = unit * k;
                    let alone = b.len() == 1;
                    if !alone {
                        // Under the other one, which is next to it.
                        let gap = gap.min(6.);
                        p.parts.push(Part { left: true, ..Part::new([head + gap, y, w - head - gap, high], Look::Soft, (b.start + 1..b.end).collect()) });
                    }
                    p.parts.push(Part::new([0., y, if alone { w } else { head }, high], Look::Solid, vec![b.start]));
                    y += high + gap;
                }
                p
            }).collect();
        }
        (1..=5.min(n)).map(|cols| {
            let rows = n.div_ceil(cols);
            let (gx, gy) = ((w / cols as f32 * 0.06).min(12.), (h / rows as f32 * 0.15).min(12.));
            let (bw, room) = ((w - gx * (cols - 1) as f32) / cols as f32, (h - gy * (rows - 1) as f32) / rows as f32);
            let bh = room.min(bw * 0.5).min(h * 0.3);
            let y0 = (h - rows as f32 * (bh + gy) + gy) / 2.;
            let parts = blocks.iter().enumerate().map(|(k, b)| Part::new([(k % cols) as f32 * (bw + gx), y0 + (k / cols) as f32 * (bh + gy), bw, bh], Look::Solid, vec![b.start])).collect();
            Plan { parts, links: vec![] }
        }).collect()
    }

    fn process(&self, w: f32, h: f32) -> Vec<Plan> {
        let blocks = self.blocks();
        let n = blocks.len();
        let under = blocks.iter().any(|b| b.len() > 1);
        let mut v = vec![];
        for rows in 1..=n {
            let cols = n.div_ceil(rows);
            // Another row that does not make them shorter is of no use.
            if rows > 1 && cols == n.div_ceil(rows - 1) {
                continue;
            }
            let bw = w / (cols as f32 + 0.35 * (cols - 1) as f32);
            let gx = bw * 0.35;
            let room = h / (rows as f32 + 0.4 * (rows - 1) as f32);
            let bh = room.min(bw * if under { 1.5 } else { 0.7 });
            let gy = if rows > 1 { ((h - bh * rows as f32) / (rows - 1) as f32).min(bh * 0.6).max(room * 0.3) } else { 0. };
            let y0 = (h - rows as f32 * (bh + gy) + gy) / 2.;
            let mut p = Plan::default();
            for (k, b) in blocks.iter().enumerate() {
                let (r, c) = (k / cols, k % cols);
                // There and back, so that the arrows are always short.
                let c = if r % 2 == 1 { cols - 1 - c } else { c };
                p.parts.push(Part::new([c as f32 * (bw + gx), y0 + r as f32 * (bh + gy), bw, bh], Look::Solid, b.clone().collect()));
                if k > 0 {
                    let sides = if k % cols == 0 { (2, 0) } else if r % 2 == 1 { (1, 3) } else { (3, 1) };
                    p.links.push(Link { from: (k - 1, sides.0), to: (k, sides.1), kind: ConnectorKind::Straight, arrow: true });
                }
            }
            v.push(p);
        }
        v
    }

    fn cycle(&self, w: f32, h: f32) -> Vec<Plan> {
        let blocks = self.blocks();
        let n = blocks.len();
        let tallest = h * if blocks.iter().any(|b| b.len() > 1) { 0.42 } else { 0.34 };
        let mut v = vec![];
        for part in [0.34f32, 0.3, 0.26, 0.22, 0.18, 0.15, 0.12, 0.1, 0.08, 0.06, 0.05, 0.04, 0.03, 0.02] {
            for shape in [0.55f32, 0.4, 0.25, 0.9] {
                let bw = w * part;
                let bh = (bw * shape).min(tallest);
                let mut boxes: Vec<[f32; 4]> = if n == 1 {
                    vec![[(w - bw) / 2., (h - bh) / 2., bw, bh]]
                } else {
                    (0..n).map(|k| {
                        // Two are in opposite corners, for an arrow to go round each side.
                        let a = if n == 2 { [1.25f32, 0.25][k] } else { k as f32 / n as f32 * 2. - 0.5 } * std::f32::consts::PI;
                        let (cx, cy) = (w / 2. + (w - bw) / 2. * a.cos(), h / 2. + (h - bh) / 2. * a.sin());
                        [cx - bw / 2., cy - bh / 2., bw, bh]
                    }).collect()
                };
                if n > 2 {
                    // An odd number of them does not reach the bottom.
                    let low = boxes.iter().map(|b| b[1]).fold(0., f32::max);
                    boxes.iter_mut().for_each(|b| b[1] *= (h - bh) / low.max(1.));
                }
                let gap = |a: [f32; 4], b: [f32; 4]| ((a[0] - b[0]).abs() - bw, (a[1] - b[1]).abs() - bh);
                let least = (bh * 0.35).min(14.);
                if (0..n).any(|i| (0..i).any(|j| { let g = gap(boxes[i], boxes[j]); g.0 < least && g.1 < least })) {
                    continue;
                }
                let mut p = Plan::default();
                for (b, c) in blocks.iter().zip(&boxes) {
                    p.parts.push(Part::new(*c, Look::Solid, b.clone().collect()));
                }
                for k in 0..if n > 1 { n } else { 0 } {
                    let (a, b) = (boxes[k], boxes[(k + 1) % n]);
                    let (gx, gy) = gap(a, b);
                    let (right, down) = (b[0] > a[0], b[1] > a[1]);
                    let (across, along) = (if right { (3, 1) } else { (1, 3) }, if down { (2, 0) } else { (0, 2) });
                    let (kind, sides) = if gx.max(gy) >= least && gx + bw / 2. >= least && gy + bh / 2. >= least {
                        // Along the outside of the ring, which is clockwise.
                        (ConnectorKind::Curved, if right == down { (across.0, along.1) } else { (along.0, across.1) })
                    } else {
                        (ConnectorKind::Straight, if gx >= gy { across } else { along })
                    };
                    p.links.push(Link { from: (k, sides.0), to: ((k + 1) % n, sides.1), kind, arrow: true });
                }
                v.push(p);
            }
        }
        v
    }

    /// The one each item hangs from.
    fn parents(&self) -> Vec<Option<usize>> {
        let mut open: Vec<usize> = vec![];
        self.items.iter().enumerate().map(|(k, i)| {
            open.truncate(i.level as usize);
            let p = open.last().copied();
            open.push(k);
            p
        }).collect()
    }
    fn hierarchy(&self, w: f32, h: f32) -> Vec<Plan> {
        let parents = self.parents();
        let n = self.items.len();
        let mut children = vec![vec![]; n];
        for (k, p) in parents.iter().enumerate() {
            if let Some(p) = p {
                children[*p].push(k);
            }
        }
        // Side by side; those with nothing under them one below another; or all of them so.
        let plan = |hanging: u8, tall: f32| {
            let hangs = |k: usize| !children[k].is_empty() && (hanging == 2 || hanging == 1 && children[k].len() > 1 && children[k].iter().all(|c| children[*c].is_empty()));
            // In boxes and the rows of them: where each one starts, and what is taken by it all.
            const ASIDE: f32 = 0.6;
            let mut at = vec![(0f32, 0usize); n];
            let mut taken = vec![(1f32, 1usize); n];
            for k in (0..n).rev() {
                if hangs(k) {
                    taken[k] = (children[k].iter().map(|c| ASIDE + taken[*c].0).fold(1., f32::max), 1 + children[k].iter().map(|c| taken[*c].1).sum::<usize>());
                } else if !children[k].is_empty() {
                    let wide = children[k].iter().map(|c| taken[*c].0).sum::<f32>() + 0.15 * (children[k].len() - 1) as f32;
                    taken[k] = (wide, 1 + children[k].iter().map(|c| taken[*c].1).max().unwrap_or(0));
                }
            }
            let (mut x, mut y) = (0f32, 0);
            for k in 0..n {
                if parents[k].is_none() && hanging == 2 {
                    at[k] = (0., y);
                    y += taken[k].1;
                    x = x.max(taken[k].0 + 0.15);
                } else if parents[k].is_none() {
                    at[k] = (x, 0);
                    x += taken[k].0 + 0.15;
                }
                let (mut cx, mut row) = (at[k].0, at[k].1 + 1);
                for c in &children[k] {
                    if hangs(k) {
                        at[*c] = (at[k].0 + ASIDE, row);
                        row += taken[*c].1;
                    } else {
                        at[*c] = (cx, row);
                        cx += taken[*c].0 + 0.15;
                    }
                }
            }
            let rows = (0..n).map(|k| at[k].1 + 1).max().unwrap_or(1);
            // Over the middle of what is under it.
            for k in (0..n).rev() {
                if !hangs(k) {
                    if let (Some(a), Some(b)) = (children[k].first(), children[k].last()) {
                        at[k].0 = (at[*a].0 + at[*b].0) / 2.;
                    }
                }
            }
            let bw = (w / (x - 0.15).max(1.)).min(w * 0.4);
            let gap = if hanging == 2 { 0.3 } else { 0.5 };
            let bh = (h / (rows as f32 + gap * (rows - 1) as f32)).min(bw * tall);
            let step = bh * (1. + gap);
            let (x0, y0) = ((w - (x - 0.15) * bw) / 2., (h - step * rows as f32 + bh * gap) / 2.);
            let mut p = Plan::default();
            for k in 0..n {
                let look = if self.items[k].level == 0 { Look::Solid } else { Look::Soft };
                p.parts.push(Part::new([x0 + at[k].0 * bw, y0 + at[k].1 as f32 * step, bw, bh], look, vec![k]));
                if let Some(up) = parents[k] {
                    p.links.push(Link { from: (up, 2), to: (k, if hangs(up) { 1 } else { 0 }), kind: ConnectorKind::Standard, arrow: false });
                }
            }
            p
        };
        vec![plan(0, 0.6), plan(1, 0.6), plan(0, 3.), plan(2, 0.6)]
    }

    fn pyramid(&self, w: f32, h: f32) -> Vec<Plan> {
        let blocks = self.blocks();
        let n = blocks.len() as f32;
        let mut inside = Plan::default();
        let side = w.min(h * 1.5);
        let (x0, high) = ((w - side) / 2., h / n);
        let gap = (high * 0.05).min(3.);
        for (k, b) in blocks.iter().enumerate() {
            let k = k as f32;
            // The gap is taken from its top, with the sides in line with those of the others.
            let (top, bottom) = (if k > 0. { side * (k * high + gap) / h } else { 0. }, side * (k + 1.) / n);
            let c = [x0 + (side - bottom) / 2., k * high + if k > 0. { gap } else { 0. }, bottom, if k > 0. { high - gap } else { high }];
            let (preset, adjust) = if k == 0. { ("triangle", None) } else { ("trapezoid", Some(((bottom - top) / 2. / c[2].min(c[3]).max(0.1) * 100_000.) as i64)) };
            inside.parts.push(Part { preset, adjust, left: false, ..Part::new(c, Look::Solid, b.clone().collect()) });
        }
        let mut beside = Plan::default();
        let side = (w * 0.6).min(h * 1.2);
        beside.parts.push(Part { preset: "triangle", adjust: None, ..Part::new([0., 0., side, h], Look::Solid, vec![]) });
        let margin = h * 0.06;
        let weights: Vec<f32> = blocks.iter().map(|b| (b.len() as f32).powf(0.8)).collect();
        let unit = (h - 2. * margin) / weights.iter().sum::<f32>();
        let mut y = margin;
        for (b, k) in blocks.iter().zip(weights) {
            let gap = (unit * 0.06).min(4.);
            beside.parts.push(Part { left: true, ..Part::new([side / 2., y + gap, w - side / 2., unit * k - 2. * gap], Look::Soft, b.clone().collect()) });
            y += unit * k;
        }
        vec![inside, beside]
    }
}
fn indent(p: &Part, level: u8, size: f32) -> f32 {
    if !p.left || p.items.is_empty() {
        return 0.;
    }
    // The panel of a list starts with the second level.
    (level as f32 - 1.).max(0.) * size
}

/// Which XML it is for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place<'a> {
    /// A slide, with its prefixes.
    Slide { p: &'a str, a: &'a str },
    Sheet,
    /// A text: an `a:graphic`, with the usual prefixes.
    Text,
}
/// A diagram laid out.
pub struct Drawn<'a> {
    diagram: &'a Diagram,
    plan: Plan,
    letter: f32,
    size: (f32, f32),
}
fn emu(v: f32) -> i64 {
    (v as f64 * 12_700.).round() as i64
}
fn contrast(a: u32, b: u32) -> f32 {
    let light = |c: u32| {
        let one = |d: u32| {
            let x = (c >> d & 255) as f32 / 255.;
            if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * one(16) + 0.7152 * one(8) + 0.0722 * one(0)
    };
    let (a, b) = (light(a) + 0.05, light(b) + 0.05);
    a.max(b) / a.min(b)
}
const ACCENT: usize = 4;
impl Look {
    /// The colour it fills with, and that of its letters: its place in the theme.
    fn colors(self, t: &Theme) -> (u32, usize) {
        let accent = t.colors[ACCENT];
        let fill = match self {
            Look::Solid | Look::On => accent,
            Look::Soft => crate::theme::tint(accent, 0.8),
            Look::Through | Look::Bare => crate::theme::tint(accent, 0.5),
        };
        let base = |k: usize| t.unmapped.map_or(t.colors[k], |c| c[k]);
        // White on the colour while it can be read, as Office does.
        let light = contrast(base(1), fill);
        (fill, if light >= 3. || light >= contrast(base(0), fill) { 1 } else { 0 })
    }
}
impl Drawn<'_> {
    /// The size of its letters in points; 0 if the texts do not fit.
    pub fn letter(&self) -> f32 {
        self.letter
    }
    /// The group, at a corner. `next`: the first number for its shapes; it returns the one after the last.
    /// `literal`: with the colours themselves, and not their names in the theme.
    pub fn xml(&self, place: Place, (x, y): (f32, f32), next: u32, name: &str, t: &Theme, literal: bool) -> (String, u32) {
        let (p, a) = match place {
            Place::Slide { p, a } => (p, a),
            Place::Sheet => ("xdr", "a"),
            Place::Text => ("wps", "a"),
        };
        let word = place == Place::Text;
        let (x, y) = if word { (0., 0.) } else { (x, y) };
        let color = |k: usize, mods: &str| {
            if literal {
                let c = t.unmapped.filter(|_| k < 4).map_or(t.colors[k], |c| c[k]);
                format!("<{a}:srgbClr val=\"{c:06X}\">{mods}</{a}:srgbClr>")
            } else {
                format!("<{a}:schemeClr val=\"{}\">{mods}</{a}:schemeClr>", crate::theme::COLOR_NAMES[k])
            }
        };
        let accent = color(ACCENT, "");
        let soft = color(ACCENT, &format!("<{a}:lumMod val=\"20000\"/><{a}:lumOff val=\"80000\"/>"));
        let frame = |f: &Xf| {
            let on = |k: &str, v: bool| if v { format!(" {k}=\"1\"") } else { String::new() };
            let rot = if f.rot != 0. { format!(" rot=\"{}\"", (f.rot * 60_000.).round() as i64) } else { String::new() };
            format!("<{a}:xfrm{rot}{}{}><{a}:off x=\"{}\" y=\"{}\"/><{a}:ext cx=\"{}\" cy=\"{}\"/></{a}:xfrm>", on("flipH", f.fh), on("flipV", f.fv), emu(f.x), emu(f.y), emu(f.w), emu(f.h))
        };
        let xf = |c: [f32; 4]| Xf { x: x + c[0], y: y + c[1], w: c[2], h: c[3], ..Xf::default() };
        let mark = format!("{MARK} {}", self.diagram.kind.code());
        // The group is the first one; in a text it has no number.
        let first = next + !word as u32;
        // What its shapes say of themselves: those of a text have it all in a row.
        let own = |tag: &str, n: u32, name: &str, rest: &str| {
            let c = format!("<{p}:cNvPr id=\"{n}\" name=\"{name}\"/>{rest}");
            match place {
                Place::Text => c,
                Place::Sheet => format!("<{p}:{tag}>{c}</{p}:{tag}>"),
                Place::Slide { .. } => format!("<{p}:{tag}>{c}<{p}:nvPr/></{p}:{tag}>"),
            }
        };
        let mut o = String::new();
        // The lines, behind.
        let boxes = self.plan.parts.len() as u32;
        let lines = self.plan.links.iter().enumerate().map(|(k, l)| {
            let [from, to] = [l.from, l.to].map(|(k, side)| {
                let part = &self.plan.parts[k];
                // An ellipse has eight places, and the others four.
                (xf(part.bbox).position(side), if part.preset == "ellipse" { side * 2 } else { side }, first + k as u32)
            });
            let (f, preset) = route(l.kind, from.0, to.0, Some(l.from.1), Some(l.to.1));
            let glue = [("stCxn", &from), ("endCxn", &to)].map(|(n, e)| format!("<{a}:{n} id=\"{}\" idx=\"{}\"/>", e.2, e.1)).concat();
            let end = if l.arrow { format!("<{a}:tailEnd type=\"triangle\" w=\"lg\" len=\"lg\"/>") } else { String::new() };
            let c = if word { "cNvCnPr" } else { "cNvCxnSpPr" };
            let tag = if word { "wsp" } else { "cxnSp" };
            let owned = own("nvCxnSpPr", first + boxes + k as u32, &format!("{mark} line {}", k + 1), &format!("<{p}:{c}>{glue}</{p}:{c}>"));
            let body = if word { "<wps:bodyPr/>" } else { "" };
            format!("<{p}:{tag}{}>{owned}<{p}:spPr>{}<{a}:prstGeom prst=\"{preset}\"><{a}:avLst/></{a}:prstGeom><{a}:ln w=\"{}\"><{a}:solidFill>{accent}</{a}:solidFill>{end}</{a}:ln></{p}:spPr>{body}</{p}:{tag}>", if place == Place::Sheet { " macro=\"\"" } else { "" }, frame(&f), emu((self.letter / 9.).clamp(0.5, 2.)))
        });
        // What reaches the sides, for the group to be as large as its box: other programs fit it to its shapes.
        let edges = self.plan.parts.iter().fold([f32::MAX, f32::MAX, 0., 0.], |e, p| [e[0].min(p.bbox[0]), e[1].min(p.bbox[1]), e[2].max(p.bbox[0] + p.bbox[2]), e[3].max(p.bbox[1] + p.bbox[3])]);
        let boxed = edges[0] > 0.5 || edges[1] > 0.5 || edges[2] < self.size.0 - 0.5 || edges[3] < self.size.1 - 0.5;
        if boxed {
            let owned = own("nvSpPr", first + boxes + self.plan.links.len() as u32, &mark, &format!("<{p}:cNvSpPr/>"));
            let (tag, body) = if word { ("wsp", "<wps:bodyPr/>") } else { ("sp", "") };
            let _ = write!(o, "<{p}:{tag}{}>{owned}<{p}:spPr>{}<{a}:prstGeom prst=\"rect\"><{a}:avLst/></{a}:prstGeom><{a}:noFill/><{a}:ln><{a}:noFill/></{a}:ln></{p}:spPr>{body}</{p}:{tag}>", if place == Place::Sheet { " macro=\"\" textlink=\"\"" } else { "" }, frame(&xf([0., 0., self.size.0, self.size.1])));
        }
        lines.for_each(|l| o += &l);
        for (k, part) in self.plan.parts.iter().enumerate() {
            let levels: Vec<String> = part.items.iter().map(|i| self.diagram.items[*i].level.to_string()).collect();
            let named = match part.items.first() {
                Some(i) => format!("{mark} {} {}", i + 1, levels.join(",")),
                None => mark.clone(),
            };
            let (_, letters) = part.look.colors(t);
            let adjust = part.adjust.map_or(String::new(), |v| format!("<{a}:gd name=\"adj\" fmla=\"val {v}\"/>"));
            let line = if part.look != Look::Soft { format!("<{a}:ln><{a}:noFill/></{a}:ln>") } else { format!("<{a}:ln w=\"9525\"><{a}:solidFill>{accent}</{a}:solidFill></{a}:ln>") };
            let fill = match part.look {
                Look::Solid => format!("<{a}:solidFill>{accent}</{a}:solidFill>"),
                Look::Soft => format!("<{a}:solidFill>{soft}</{a}:solidFill>"),
                Look::Through => format!("<{a}:solidFill>{}</{a}:solidFill>", color(ACCENT, &format!("<{a}:alpha val=\"50000\"/>"))),
                Look::Bare | Look::On => format!("<{a}:noFill/>"),
            };
            let place_of = Xf { fv: part.turned, ..xf(part.bbox) };
            let [mx, my] = part.margins().map(emu);
            let body = format!("bodyPr wrap=\"square\" lIns=\"{mx}\" tIns=\"{my}\" rIns=\"{mx}\" bIns=\"{my}\" rtlCol=\"0\" anchor=\"ctr\"><{a}:noAutofit/>");
            let owned = own("nvSpPr", first + k as u32, &named, &format!("<{p}:cNvSpPr/>"));
            let tag = if word { "wsp" } else { "sp" };
            let _ = write!(o, "<{p}:{tag}{}>{owned}<{p}:spPr>{}<{a}:prstGeom prst=\"{}\"><{a}:avLst>{adjust}</{a}:avLst></{a}:prstGeom>{fill}{line}</{p}:spPr>", if place == Place::Sheet { " macro=\"\" textlink=\"\"" } else { "" }, frame(&place_of), part.preset);
            let texts = if word { self.word_texts(part, letters, t, literal) } else { self.texts(part, a, &color(letters, "")) };
            let _ = match (word, part.items.is_empty()) {
                (true, true) => write!(o, "<{p}:{body}</{p}:bodyPr></{p}:{tag}>"),
                (true, false) => write!(o, "<{p}:txbx><w:txbxContent>{texts}</w:txbxContent></{p}:txbx><{p}:{body}</{p}:bodyPr></{p}:{tag}>"),
                (false, _) => write!(o, "<{p}:txBody><{a}:{body}</{a}:bodyPr><{a}:lstStyle/>{texts}</{p}:txBody></{p}:{tag}>"),
            };
        }
        let after = first + boxes + self.plan.links.len() as u32 + boxed as u32;
        let (off, ext) = (format!("x=\"{}\" y=\"{}\"", emu(x), emu(y)), format!("cx=\"{}\" cy=\"{}\"", emu(self.size.0), emu(self.size.1)));
        let whole = format!("<{a}:xfrm><{a}:off {off}/><{a}:ext {ext}/><{a}:chOff {off}/><{a}:chExt {ext}/></{a}:xfrm>");
        let group = match place {
            Place::Text => format!("<a:graphic><a:graphicData uri=\"{WPG}\"><wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr>{whole}</wpg:grpSpPr>{o}</wpg:wgp></a:graphicData></a:graphic>"),
            _ => {
                let more = if place == Place::Sheet { String::new() } else { format!("<{p}:nvPr/>") };
                format!("<{p}:grpSp><{p}:nvGrpSpPr><{p}:cNvPr id=\"{next}\" name=\"{}\" descr=\"{}\"/><{p}:cNvGrpSpPr/>{more}</{p}:nvGrpSpPr><{p}:grpSpPr>{whole}</{p}:grpSpPr>{o}</{p}:grpSp>", escape(name), escape(&self.diagram.said()))
            }
        };
        (group, after)
    }
    /// The size of an item, whether it is bold, where it starts and what is left above it.
    fn look_of(&self, part: &Part, n: usize, k: usize) -> (f32, bool, f32, f32) {
        let level = self.diagram.items[k].level;
        let size = if level == 0 || self.diagram.kind == Kind::Hierarchy { self.letter } else { smaller(self.letter) }.max(SMALLEST);
        (size, level == 0, indent(part, level, size), if n > 0 { size * 0.25 } else { 0. })
    }
    fn texts(&self, part: &Part, a: &str, color: &str) -> String {
        let lang = crate::text_language();
        let mut o = String::new();
        for (n, k) in part.items.iter().enumerate() {
            let (size, bold, left, before) = self.look_of(part, n, *k);
            let _ = write!(o, "<{a}:p><{a}:pPr marL=\"{}\" indent=\"0\" algn=\"{}\"><{a}:lnSpc><{a}:spcPct val=\"100000\"/></{a}:lnSpc><{a}:spcBef><{a}:spcPts val=\"{}\"/></{a}:spcBef><{a}:spcAft><{a}:spcPts val=\"0\"/></{a}:spcAft><{a}:buNone/></{a}:pPr><{a}:r><{a}:rPr lang=\"{lang}\" sz=\"{}\" b=\"{}\"><{a}:solidFill>{color}</{a}:solidFill><{a}:latin typeface=\"+mn-lt\"/><{a}:ea typeface=\"+mn-ea\"/><{a}:cs typeface=\"+mn-cs\"/></{a}:rPr><{a}:t>{}</{a}:t></{a}:r></{a}:p>", emu(left), if part.left { "l" } else { "ctr" }, (before * 100.).round() as i64, (size * 100.).round() as i64, bold as u8, escape(&self.diagram.items[*k].text));
        }
        if part.items.is_empty() {
            let _ = write!(o, "<{a}:p><{a}:endParaRPr lang=\"{lang}\"/></{a}:p>");
        }
        o
    }
    fn word_texts(&self, part: &Part, color: usize, t: &Theme, literal: bool) -> String {
        let value = t.unmapped.map_or(t.colors[color], |c| c[color]);
        let named = if literal { String::new() } else { format!(" w:themeColor=\"{}\"", ["dark1", "light1"][color & 1]) };
        let by = if literal { "" } else { " w:asciiTheme=\"minorHAnsi\" w:hAnsiTheme=\"minorHAnsi\"" };
        let font = escape(&t.minor);
        let mut o = String::new();
        for (n, k) in part.items.iter().enumerate() {
            let (size, bold, left, before) = self.look_of(part, n, *k);
            let twips = |v: f32| (v * 20.).round() as i64;
            let bold = if bold { "<w:b/><w:bCs/>" } else { "<w:b w:val=\"0\"/><w:bCs w:val=\"0\"/>" };
            let _ = write!(o, "<w:p><w:pPr><w:spacing w:before=\"{}\" w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/><w:ind w:left=\"{}\" w:right=\"0\" w:firstLine=\"0\"/><w:jc w:val=\"{}\"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii=\"{font}\" w:hAnsi=\"{font}\"{by}/>{bold}<w:color w:val=\"{value:06X}\"{named}/><w:sz w:val=\"{3}\"/><w:szCs w:val=\"{3}\"/></w:rPr><w:t xml:space=\"preserve\">{4}</w:t></w:r></w:p>", twips(before), twips(left), if part.left { "left" } else { "center" }, (size * 2.).round() as i64, escape(&self.diagram.items[*k].text));
        }
        o
    }
}
const WPG: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup";

/// The list a group was made from, with its texts as they are now. `None` if it is not one of these, or if something
/// that was not made with it has been put inside.
pub fn read(group: &Elem) -> Option<Diagram> {
    let named = |e: &Elem| -> Option<String> {
        let own = e.child("cNvPr").or_else(|| e.elems().find(|x| x.local().starts_with("nv"))?.child("cNvPr"))?;
        own.attr("name")
    };
    let mut found: Option<Kind> = None;
    let mut parts: Vec<(usize, Vec<Item>)> = vec![];
    for e in group.elems() {
        if !["sp", "cxnSp", "wsp", "grpSp", "wgp", "pic", "graphicFrame", "AlternateContent"].contains(&e.local()) {
            continue;
        }
        let name = named(e)?;
        let mut words = name.split(' ');
        let kind = (words.next() == Some(MARK)).then(|| words.next()).flatten().and_then(|w| Kind::ALL.into_iter().find(|k| k.code() == w))?;
        if found.is_some_and(|k| k != kind) {
            return None;
        }
        found = Some(kind);
        // Neither the lines nor what has no text of its own.
        let Some(at) = words.next().and_then(|w| w.parse::<usize>().ok()) else { continue };
        let levels: Vec<u8> = words.next()?.split(',').map_while(|l| l.parse().ok()).collect();
        let last = *levels.last()?;
        let mut texts = vec![];
        paragraphs(e, &mut texts);
        let items = texts.into_iter().filter(|t| !t.trim().is_empty()).enumerate().map(|(k, t)| Item { level: levels.get(k).copied().unwrap_or(last), text: t.split_whitespace().collect::<Vec<_>>().join(" ") }).collect();
        parts.push((at, items));
    }
    parts.light_sort_by_key(|p| p.0);
    let items = in_order(parts.into_iter().flat_map(|p| p.1).collect());
    let d = Diagram { kind: found?, items };
    d.check().is_ok().then_some(d)
}
/// The text of each paragraph of a shape, of a text or of a slide.
pub fn paragraphs(e: &Elem, v: &mut Vec<String>) {
    for x in e.elems() {
        match x.local() {
            "Fallback" => {}
            "p" => {
                let mut s = String::new();
                x.walk(&mut |t| match t.local() {
                    "t" => s += &t.text(),
                    "br" | "tab" | "cr" => s.push(' '),
                    _ => {}
                });
                v.push(s);
            }
            _ => paragraphs(x, v),
        }
    }
}

#[cfg(test)]
#[path = "diagram_tests.rs"]
mod tests;

//! Tables on a slide, with their styles.
use ooxml::light_sort::LightSort as _;
use crate::text::Inheritance;
use crate::{emu, hatch, is_true, Slide, Batch};
use render::{Command, Figure, Paint, Stroke};
use ooxml::xml::Node;
use ooxml::Relationships;
use ooxml::table_styles::Place;
use render::geometry::GeomPath;
use std::collections::HashMap;
use std::sync::Arc;

/// Styles by their identifier, or that nobody knows them.
pub(crate) type Known = HashMap<String, Option<Arc<Node>>>;
/// Identifiers a file can make up.
const MAX_KNOWN: usize = 200;
/// How strong a line that the cell itself has is, against those of the parts of the style.
const OWN: u8 = u8::MAX;

/// A line between two cells or at the edge of the table.
struct Edge {
    strong: u8,
    from: (f32, f32),
    to: (f32, f32),
    stroke: Stroke,
    double: bool,
}
impl Edge {
    /// The rectangle it covers.
    fn outline(&self) -> Vec<(f32, f32)> {
        let (t, ((x0, y0), (x1, y1))) = (self.stroke.thickness, (self.from, self.to));
        let (dx, dy) = if x0 == x1 { (t, 0.) } else { (0., t) };
        corners([x0 - dx / 2., y0 - dy / 2., x1 - x0 + dx, y1 - y0 + dy])
    }
    fn draw(&self, o: &mut Vec<Command>) {
        let (t, (a, b)) = (self.stroke, (self.from, self.to));
        let mut one = |a: (f32, f32), b: (f32, f32), thickness: f32| {
            o.push(match t.dash {
                // A plain line only has even dashes.
                render::Dash::Pattern(_) | render::Dash::Own(..) => Command::Figure(Box::new(Figure { contours: vec![(vec![a, b], false)], fill: None, stroke: Some(Stroke { thickness, ..t }) })),
                _ => Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness, color: t.color, dash: t.dash },
            })
        };
        if !self.double {
            return one(a, b, t.thickness);
        }
        // Each of the two takes a third of the width.
        let third = t.thickness / 3.;
        let (dx, dy) = if a.0 == b.0 { (third, 0.) } else { (0., third) };
        for k in [-1., 1.] {
            one((a.0 + k * dx, a.1 + k * dy), (b.0 + k * dx, b.1 + k * dy), third);
        }
    }
}

/// What the text of a table made by LibreOffice needs, whose rows do not grow as those of PowerPoint.
struct Needs {
    /// Of each row, by its cells of one row.
    least: Vec<f32>,
    /// The cells of more rows: the first one, the one after the last one, and their height.
    merged: Vec<(usize, usize, f32)>,
}
impl Needs {
    fn add(&mut self, from: usize, to: usize, uses: f32) {
        if to == from + 1 {
            self.least[from] = self.least[from].max(uses);
        } else {
            self.merged.push((from, to, uses));
        }
    }
    /// Makes room for all of it. The last row of a merged cell takes what is left, or all of it when the cell begins
    /// in the first row; for that, the other rows give what they do not need until the table is as high as its frame.
    fn fit(&mut self, rows: &mut [f32], frame: f32) {
        for (h, least) in rows.iter_mut().zip(&self.least) {
            *h = h.max(*least);
        }
        let before: f32 = rows.iter().sum();
        self.merged.light_sort_by_key(|c| c.1);
        for again in [false, true] {
            for &(from, to, uses) in &self.merged {
                let others: f32 = if from == 0 { 0. } else { rows[from..to - 1].iter().sum() };
                let least = &mut self.least[to - 1];
                *least = least.max(uses - others);
                rows[to - 1] = rows[to - 1].max(*least);
            }
            let all: f32 = rows.iter().sum();
            let mut left = (all - before).min(all - frame);
            // Each one in proportion to its height; what one cannot give, the others do.
            for _ in 0..if again { 0 } else { 100 } {
                let all: f32 = rows.iter().zip(&self.least).filter(|(h, least)| h > least).map(|(h, _)| *h).sum();
                if left < 0.01 || all <= 0. {
                    break;
                }
                let part = left / all;
                for (h, least) in rows.iter_mut().zip(&self.least).filter(|(h, least)| **h > **least) {
                    let less = (*h * part).min(*h - least);
                    *h -= less;
                    left -= less;
                }
            }
        }
    }
}

impl Slide<'_, '_> {
    /// Returns how tall it is.
    pub(crate) fn table(&mut self, t: &Node, rels: &Arc<Relationships>, [x, y, width, height]: [f32; 4], o: &mut Batch) -> f32 {
        let pr = t.child("tblPr");
        let op = |k: &str| is_true(pr.and_then(|p| p.attr(k)));
        let tables = self.m.tables.clone();
        let id = pr.and_then(|p| p.child("tableStyleId")).map(|i| i.text.trim());
        let own = id.and_then(|id| tables.as_ref()?.all_items("tblStyle").find(|s| s.attr("styleId").is_some_and(|s| s.eq_ignore_ascii_case(id))));
        let known = id.filter(|_| own.is_none()).and_then(|id| self.known_style(id));
        let style = own.or(known.as_deref());
        let mut widths: Vec<f32> = t.child("tblGrid").into_iter().flat_map(|g| g.all_items("gridCol")).take(1000).map(|c| emu(c, "w").max(1.)).collect();
        let rows: Vec<&Node> = t.all_items("tr").take(5000).collect();
        if widths.is_empty() || rows.is_empty() {
            return height;
        }
        // Inside a group the table shrinks with it.
        let sum: f32 = widths.iter().sum();
        if width > 1. && (sum - width).abs() > width * 0.02 {
            widths.iter_mut().for_each(|a| *a *= width / sum);
        }
        let (nf, nc) = (rows.len(), widths.len());
        let on = ["firstRow", "lastRow", "bandRow", "firstCol", "lastCol", "bandCol"].map(op);
        struct Cell<'n> {
            n: &'n Node,
            f: usize,
            c: usize,
            ff: usize,
            cf: usize,
            place: Place,
            /// The parts of the style that apply to it, from strongest to weakest.
            parts: Vec<(u8, &'n Node)>,
        }
        let mut cells = vec![];
        for (f, r) in rows.iter().enumerate() {
            for (c, n) in r.all_items("tc").take(nc).enumerate() {
                if is_true(n.attr("hMerge")) || is_true(n.attr("vMerge")) {
                    continue;
                }
                let g = |k: &str| n.num::<usize>(k).unwrap_or(1).clamp(1, 10_000);
                let (ff, cf) = ((f + g("rowSpan")).min(nf), (c + g("gridSpan")).min(nc));
                let place = Place { row: f, col: c, row_end: ff, col_end: cf, rows: nf, cols: nc, on };
                cells.push(Cell { n, f, c, ff, cf, place, parts: style.map(|s| place.parts(s)).unwrap_or_default() });
            }
        }
        let xs: Vec<f32> = std::iter::once(x).chain(widths.iter().scan(x, |a, w| { *a += w; Some(*a) })).collect();
        let mut heights: Vec<f32> = rows.iter().map(|r| emu(r, "h").clamp(0., 5000.)).collect();
        let def = self.m.default.clone();
        let empty = Node::default();
        // First measure, and the rows grow with what they hold; then paint.
        let mut needs = Needs { least: vec![0.; nf], merged: vec![] };
        let mut fills = vec![None; if self.m.edit { cells.len() } else { 0 }];
        for paints in [false, true] {
            if paints && self.m.font_lines {
                needs.fit(&mut heights, height);
            }
            let ys: Vec<f32> = std::iter::once(y).chain(heights.iter().scan(y, |a, h| { *a += h; Some(*a) })).collect();
            if paints {
                let backed = self.table_back(pr, style, [xs[0], ys[0], xs[nc] - xs[0], ys[nf] - ys[0]], rels, o);
                let under = o.cmds.len();
                let mut shaded = vec![];
                for (i, k) in cells.iter().enumerate() {
                    let bbox = [xs[k.c], ys[k.f], xs[k.cf] - xs[k.c], ys[k.ff] - ys[k.f]];
                    let own = k.n.child("tcPr").and_then(|p| self.fill(p, None, bbox, rels));
                    // The strongest that says something, even that there is none.
                    let fill = own.or_else(|| k.parts.iter().find_map(|(_, p)| self.fill_or_theme(p.child("tcStyle")?, bbox, rels))).flatten();
                    if let (Some(f), Some(Paint::Solid(c, _))) = (fills.get_mut(i), &fill) {
                        *f = Some(*c);
                    }
                    if let Some(r) = fill {
                        shaded.push((corners(bbox), true));
                        o.cmds.push(filled(bbox, r));
                    }
                    let pattern = k.n.child("tcPr").and_then(|p| p.child("pattFill"));
                    if let Some(h) = pattern.and_then(|f| hatch::exactly(f.attr("prst")?, self.theme.color_alpha(f.child("fgClr")?, None)?.0, k.n.child("tcPr").and_then(crate::layers::own_ext))) {
                        hatch::lines(&[(corners(bbox), true)], &h, &mut o.cmds);
                    }
                }
                let mut edges = vec![];
                for k in &cells {
                    let (x0, x1, y0, y1) = (xs[k.c], xs[k.cf], ys[k.f], ys[k.ff]);
                    for (side, (own, from, to)) in [("lnL", (x0, y0), (x0, y1)), ("lnR", (x1, y0), (x1, y1)), ("lnT", (x0, y0), (x1, y0)), ("lnB", (x0, y1), (x1, y1))].into_iter().enumerate() {
                        let ln = k.n.child("tcPr").and_then(|p| p.child(own)).filter(|l| !l.children.is_empty());
                        let (strong, stroke, double) = match ln {
                            Some(l) => (OWN, self.stroke(&[l], None), is_double(l)),
                            None => {
                                let Some((strong, q)) = k.parts.iter().find_map(|(s, p)| Some((*s, k.place.line(p, side)?))) else { continue };
                                match (q.child("ln"), q.child("lnRef")) {
                                    (Some(l), _) => (strong, self.stroke(&[l], None), is_double(l)),
                                    (_, Some(r)) => (strong, self.stroke(&[], Some((r.num("idx").unwrap_or(0), self.theme.color_dml(r)))), false),
                                    _ => continue,
                                }
                            }
                        };
                        edges.extend(stroke.map(|stroke| Edge { strong, from, to, stroke, double }));
                    }
                }
                // The two cells beside a line may each say one: that of the stronger part is seen.
                edges.light_sort_by_key(|e| e.strong);
                edges.iter().for_each(|e| e.draw(&mut o.cmds));
                // Without a background of its own, the shadow is that of its cells and its lines.
                if let Some(s) = pr.and_then(|p| p.child("effectLst")).filter(|_| !backed).and_then(|l| self.shadow_in(l, None, 0.)) {
                    shaded.extend(edges.iter().map(|e| (e.outline(), true)));
                    let mut v = vec![];
                    s.draw(&[GeomPath { contours: shaded, fill: true, ..Default::default() }], true, None, 0., &mut self.m.effects, &mut v);
                    o.cmds.splice(under..under, v);
                }
            }
            for (i, k) in cells.iter().enumerate() {
                let Some(tx) = k.n.child("txBody") else { continue };
                let pr = k.n.child("tcPr").unwrap_or(&empty);
                // The margins of a cell have different names.
                let m = |a: &str, d: u32| pr.attr(a).map_or(d.to_string(), |v| v.chars().filter(|c| c.is_ascii_digit() || *c == '-').collect());
                // LibreOffice leaves what is turned at the left of its cell, wherever it is told to be.
                let anchor = match (pr.attr("vert").filter(|_| self.m.font_lines), pr.attr("anchor")) {
                    (Some("vert"), _) => "b",
                    (Some("vert270"), _) => "t",
                    (_, Some("ctr")) => "ctr",
                    (_, Some("b")) => "b",
                    _ => "t",
                };
                let body = format!(
                    "<bodyPr lIns='{}' rIns='{}' tIns='{}' bIns='{}' anchor='{}' vert='{}'/>",
                    m("marL", 91440), m("marR", 91440), m("marT", 45720), m("marB", 45720),
                    anchor,
                    match pr.attr("vert") { Some("vert") => "vert", Some("vert270") => "vert270", _ => "horz" }
                );
                let Ok(body) = Node::read(body.as_bytes()) else { continue };
                let st: Vec<&Node> = k.parts.iter().filter_map(|p| p.1.child("tcTxStyle")).collect();
                let color = st.iter().find_map(|s| self.theme.color_dml(s).or_else(|| self.theme.color_dml(s.child("fontRef")?)));
                let bold = st.iter().find_map(|s| s.attr("b")).map(|b| b == "on");
                let lists: Vec<&Node> = tx.child("lstStyle").into_iter().chain(&def).collect();
                let n = tx.child("lstStyle").is_some() as usize;
                let h = Inheritance { lists, bodies: vec![&body], color: color.map(|c| (n, c)), bold, over: false };
                let bbox = [xs[k.c], ys[k.f], xs[k.cf] - xs[k.c], ys[k.ff] - ys[k.f]];
                let before = std::mem::replace(&mut self.rels, rels.clone());
                let (h0, p0) = (o.checkpoints.len(), o.pars.len());
                let mut uses = self.text(tx, &h, bbox, o, paints);
                if !paints && matches!(pr.attr("vert"), Some("vert" | "vert270")) {
                    // What does not fit across would be over the next cell: its lines get longer, up to the height of a usual slide.
                    let (mut tall, most) = (bbox[3], bbox[3].max(540.));
                    for _ in 0..4 {
                        if uses <= bbox[2] + 0.5 || tall >= most {
                            break;
                        }
                        tall = (tall.max(10.) * (uses / bbox[2].max(1.)).clamp(1.1, 4.)).min(most);
                        uses = self.text(tx, &h, [bbox[0], bbox[1], bbox[2], tall], o, false);
                    }
                    uses = if tall > bbox[3] { tall } else { 0. };
                }
                self.rels = before;
                if paints && self.m.edit {
                    let text = crate::TextView { body: tx.id, bbox, checkpoints: o.checkpoints.drain(h0..).collect(), paragraphs: o.pars.drain(p0..).collect(), frame: crate::text::frame(&h.bodies), ..Default::default() };
                    self.cells.push(crate::CellView { row: k.f, col: k.c, rows: k.ff - k.f, cols: k.cf - k.c, bbox, text, fill: fills[i] });
                }
                if !paints && self.m.font_lines {
                    needs.add(k.f, k.ff, uses);
                } else if !paints {
                    let any: f32 = heights[k.f..k.ff].iter().sum();
                    heights[k.ff - 1] += (uses - any).max(0.);
                }
            }
        }
        heights.iter().sum()
    }
    /// A style the file does not define, made once.
    fn known_style(&mut self, id: &str) -> Option<Arc<Node>> {
        if let Some(s) = self.m.known.get(id) {
            return s.clone();
        }
        let s = ooxml::table_styles::known(id).map(Arc::new);
        if self.m.known.len() < MAX_KNOWN {
            self.m.known.insert(id.into(), s.clone());
        }
        s
    }
    /// The fill an element says, itself or by one of the theme.
    fn fill_or_theme(&mut self, n: &Node, bbox: [f32; 4], rels: &Relationships) -> Option<Option<Paint>> {
        if let Some(f) = n.child("fill").and_then(|f| self.fill(f, None, bbox, rels)) {
            return Some(f);
        }
        let r = n.child("fillRef")?;
        let i = r.num::<usize>("idx").filter(|i| *i > 0)?;
        let c = self.theme.color_dml(r);
        let own = self.styles.as_ref().map(|t| t.rels.clone());
        let f = self.format("fillStyleLst", i - 1).cloned().and_then(|f| self.single_fill(&f, c, bbox, own.as_deref().unwrap_or(rels)));
        Some(f.flatten().or(c.map(|c| Paint::Solid(c, 1.))))
    }
    /// What is behind all the cells, with its shadow: that of the table, or that of its style.
    /// Whether there is something.
    fn table_back(&mut self, pr: Option<&Node>, style: Option<&Node>, bbox: [f32; 4], rels: &Relationships, o: &mut Batch) -> bool {
        let back = style.and_then(|s| s.child("tblBg"));
        let own = pr.and_then(|p| self.fill(p, None, bbox, rels));
        let Some(fill) = own.or_else(|| self.fill_or_theme(back?, bbox, rels)).flatten() else { return false };
        let shadow = match pr.and_then(|p| p.child("effectLst")).or_else(|| back?.path(&["effect", "effectLst"])) {
            Some(l) => self.shadow_in(l, None, 0.),
            None => back.and_then(|b| b.child("effectRef")).and_then(|r| self.effects_of_theme(r)).and_then(|(l, c)| self.shadow_in(l, c, 0.)),
        };
        if let Some(s) = shadow {
            s.draw(&[GeomPath { contours: vec![(corners(bbox), true)], fill: true, ..Default::default() }], true, None, 0., &mut self.m.effects, &mut o.cmds);
        }
        o.cmds.push(filled(bbox, fill));
        true
    }
}
fn corners([x, y, w, h]: [f32; 4]) -> Vec<(f32, f32)> {
    vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
}
fn filled(bbox: [f32; 4], r: Paint) -> Command {
    let [x, y, w, h] = bbox;
    match r {
        Paint::Solid(c, a) if a >= 1. => Command::Rect { x, y, w, h, color: c },
        r => Command::Figure(Box::new(Figure { contours: vec![(corners(bbox), true)], fill: Some(r), stroke: None })),
    }
}
fn is_double(ln: &Node) -> bool {
    ln.attr("cmpd") == Some("dbl")
}

#[test]
fn the_rows_of_a_merged_cell() {
    let fit = |least: &[f32], merged: &[(usize, usize, f32)], rows: &[f32], frame: f32| {
        let mut n = Needs { least: vec![0.; rows.len()], merged: vec![] };
        least.iter().enumerate().for_each(|(i, v)| n.add(i, i + 1, *v));
        merged.iter().for_each(|m| n.add(m.0, m.1, m.2));
        let mut v = rows.to_vec();
        n.fit(&mut v, frame);
        v.iter().map(|h| h.round()).collect::<Vec<_>>()
    };
    let least = [16.; 3];
    // With room for it, nothing moves; nor do the others when a cell of one row grows.
    assert_eq!(fit(&least, &[(0, 2, 28.)], &[28.; 3], 84.), [28., 28., 28.]);
    assert_eq!(fit(&[16., 50., 16.], &[], &[28.; 3], 84.), [28., 50., 28.]);
    // From the first row, the last one takes it all, and the others give what they can.
    assert_eq!(fit(&least, &[(0, 2, 52.)], &[28.; 3], 84.), [16., 52., 16.]);
    assert_eq!(fit(&least, &[(0, 2, 75.)], &[28.; 3], 84.), [16., 75., 16.]);
    // From another one, what is left; also of what the others have given.
    assert_eq!(fit(&least, &[(1, 3, 75.)], &[28.; 3], 84.), [19., 19., 57.]);
    // The frame has room.
    assert_eq!(fit(&least, &[(0, 2, 52.)], &[28.; 3], 200.), [28., 52., 28.]);
}

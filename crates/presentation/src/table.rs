//! Tables on a slide, with their styles.
use crate::text::Inheritance;
use crate::{emu, is_true, Slide, Batch};
use render::{Figure, Command, Stroke};
use ooxml::xml::Node;
use ooxml::Relationships;
use std::sync::Arc;

/// The common styles, which many programs use without writing them in the file.
fn known(id: &str) -> Option<Node> {
    let a = match id {
        "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}" => "accent1",
        "{21E4AEA4-8DFA-4A89-87EB-49C32662AFE0}" => "accent2",
        "{F5AB1C69-6EDB-4FF4-983F-18BD219EF322}" => "accent3",
        "{00A15C55-8517-42AA-B614-E9B94910E393}" => "accent4",
        "{7DF18680-E054-41AD-8BC1-D1AEF772440D}" => "accent5",
        "{93296810-A885-4BE3-A3E7-6D5BEEA58F35}" => "accent6",
        "{073A0DAA-6AF3-43AB-8588-CEC1D06C72B9}" => "dk1",
        "{5940675A-B579-460E-94D1-54222C63F5DA}" => {
            let l = |k: &str| format!("<{k}><ln w='12700'><solidFill><schemeClr val='tx1'/></solidFill></ln></{k}>");
            let b: String = ["left", "right", "top", "bottom", "insideH", "insideV"].map(l).concat();
            return Node::read(format!("<tblStyle><wholeTbl><tcTxStyle><schemeClr val='tx1'/></tcTxStyle><tcStyle><tcBdr>{b}</tcBdr></tcStyle></wholeTbl></tblStyle>").as_bytes()).ok();
        }
        _ => return None,
    };
    let l = |k: &str, w: u32| format!("<{k}><ln w='{w}'><solidFill><schemeClr val='lt1'/></solidFill></ln></{k}>");
    let b: String = ["left", "right", "top", "bottom", "insideH", "insideV"].map(|k| l(k, 12700)).concat();
    let f = |m: &str| format!("<fill><solidFill><schemeClr val='{a}'>{m}</schemeClr></solidFill></fill>");
    let header = |k: &str, border: &str| format!("<{k}><tcTxStyle b='on'><schemeClr val='lt1'/></tcTxStyle><tcStyle><tcBdr>{border}</tcBdr>{}</tcStyle></{k}>", f(""));
    Node::read(
        format!(
            "<tblStyle><wholeTbl><tcTxStyle><schemeClr val='dk1'/></tcTxStyle><tcStyle><tcBdr>{b}</tcBdr>{}</tcStyle></wholeTbl><band1H><tcStyle>{}</tcStyle></band1H><band1V><tcStyle>{}</tcStyle></band1V>{}{}{}{}</tblStyle>",
            f("<tint val='20000'/>"),
            f("<tint val='40000'/>"),
            f("<tint val='40000'/>"),
            header("firstRow", &l("bottom", 38100)),
            header("lastRow", &l("top", 38100)),
            header("firstCol", ""),
            header("lastCol", "")
        )
        .as_bytes(),
    )
    .ok()
}

impl Slide<'_, '_> {
    pub(crate) fn table(&mut self, t: &Node, rels: &Arc<Relationships>, [x, y, width, _]: [f32; 4], o: &mut Batch) {
        let pr = t.child("tblPr");
        let op = |k: &str| is_true(pr.and_then(|p| p.attr(k)));
        let id = pr.and_then(|p| p.child("tableStyleId")).map(|i| i.text.trim().to_string());
        let style = id.as_ref().and_then(|id| self.m.tables.as_ref().and_then(|t| t.all_items("tblStyle").find(|s| s.attr("styleId") == Some(id))).cloned().or_else(|| known(id)));
        let mut widths: Vec<f32> = t.child("tblGrid").into_iter().flat_map(|g| g.all_items("gridCol")).take(1000).map(|c| emu(c, "w").max(1.)).collect();
        let rows: Vec<&Node> = t.all_items("tr").take(5000).collect();
        if widths.is_empty() || rows.is_empty() {
            return;
        }
        // Inside a group the table shrinks with it.
        let sum: f32 = widths.iter().sum();
        if width > 1. && (sum - width).abs() > width * 0.02 {
            widths.iter_mut().for_each(|a| *a *= width / sum);
        }
        let (nf, nc) = (rows.len(), widths.len());
        // Parts of the style that apply to a cell, from strongest to weakest.
        let parts = |f: usize, c: usize| -> Vec<&Node> {
            let Some(e) = &style else { return vec![] };
            let (pf, uf, pc, uc) = (op("firstRow") && f == 0, op("lastRow") && f + 1 == nf, op("firstCol") && c == 0, op("lastCol") && c + 1 == nc);
            let mut v = vec![];
            for (allowed, k) in [(pf && pc, "nwCell"), (pf && uc, "neCell"), (uf && pc, "swCell"), (uf && uc, "seCell"), (pf, "firstRow"), (uf, "lastRow"), (pc, "firstCol"), (uc, "lastCol")] {
                v.extend(e.child(k).filter(|_| allowed));
            }
            if op("bandRow") && !pf && !uf {
                v.extend(e.child(if (f - op("firstRow") as usize) % 2 == 0 { "band1H" } else { "band2H" }));
            }
            if op("bandCol") && !pc && !uc {
                v.extend(e.child(if (c - op("firstCol") as usize) % 2 == 0 { "band1V" } else { "band2V" }));
            }
            v.extend(e.child("wholeTbl"));
            v
        };
        struct Cell<'n> {
            n: &'n Node,
            f: usize,
            c: usize,
            ff: usize,
            cf: usize,
        }
        let mut cells = vec![];
        for (f, r) in rows.iter().enumerate() {
            for (c, n) in r.all_items("tc").take(nc).enumerate() {
                if is_true(n.attr("hMerge")) || is_true(n.attr("vMerge")) {
                    continue;
                }
                let g = |k: &str| n.num::<usize>(k).unwrap_or(1).clamp(1, 10_000);
                cells.push(Cell { n, f, c, ff: (f + g("rowSpan")).min(nf), cf: (c + g("gridSpan")).min(nc) });
            }
        }
        let xs: Vec<f32> = std::iter::once(x).chain(widths.iter().scan(x, |a, w| { *a += w; Some(*a) })).collect();
        let mut heights: Vec<f32> = rows.iter().map(|r| emu(r, "h").clamp(0., 5000.)).collect();
        let def = self.m.default.clone();
        let empty = Node::default();
        // First measure, and the rows grow with what they hold; then paint.
        for paints in [false, true] {
            let ys: Vec<f32> = std::iter::once(y).chain(heights.iter().scan(y, |a, h| { *a += h; Some(*a) })).collect();
            if paints {
                for k in &cells {
                    let bbox = [xs[k.c], ys[k.f], xs[k.cf] - xs[k.c], ys[k.ff] - ys[k.f]];
                    let own = k.n.child("tcPr").and_then(|p| self.fill(p, None, bbox, rels));
                    let fill = match own {
                        Some(r) => r,
                        None => {
                            let mut r = None;
                            for p in parts(k.f, k.c) {
                                let Some(s) = p.child("tcStyle") else { continue };
                                r = s.child("fill").and_then(|f| self.fill(f, None, bbox, rels));
                                if r.is_none() {
                                    r = s.child("fillRef").filter(|f| f.attr("idx") != Some("0")).and_then(|f| self.theme.color_dml(f)).map(|c| Some(render::Paint::Solid(c, 1.)));
                                }
                                if r.is_some() {
                                    break;
                                }
                            }
                            r.flatten()
                        }
                    };
                    if let Some(r) = fill {
                        let [x, y, w, h] = bbox;
                        o.cmds.push(match r {
                            render::Paint::Solid(c, a) if a >= 1. => Command::Rect { x, y, w, h, color: c },
                            r => Command::Figure(Box::new(Figure { contours: vec![(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)], fill: Some(r), stroke: None })),
                        });
                    }
                }
                for k in &cells {
                    let (x0, x1, y0, y1) = (xs[k.c], xs[k.cf], ys[k.f], ys[k.ff]);
                    for (own, outside, inside, border, a, b) in [
                        ("lnL", "left", "insideV", k.c == 0, (x0, y0), (x0, y1)),
                        ("lnR", "right", "insideV", k.cf == nc, (x1, y0), (x1, y1)),
                        ("lnT", "top", "insideH", k.f == 0, (x0, y0), (x1, y0)),
                        ("lnB", "bottom", "insideH", k.ff == nf, (x0, y1), (x1, y1)),
                    ] {
                        let ln = k.n.child("tcPr").and_then(|p| p.child(own));
                        let t: Option<Stroke> = match ln {
                            Some(l) if !l.children.is_empty() => self.stroke(&[l], None),
                            _ => parts(k.f, k.c).into_iter().find_map(|p| {
                                let b = p.path(&["tcStyle", "tcBdr"])?;
                                let whole = p.is("wholeTbl");
                                let q = if border || !whole { b.child(outside).or(if border { None } else { b.child(inside) }) } else { b.child(inside) }?;
                                Some(match (q.child("ln"), q.child("lnRef")) {
                                    (Some(l), _) => self.stroke(&[l], None),
                                    (_, Some(r)) => self.stroke(&[], Some((r.num("idx").unwrap_or(0), self.theme.color_dml(r)))),
                                    _ => None,
                                })
                            }).flatten(),
                        };
                        if let Some(t) = t {
                            o.cmds.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: t.thickness, color: t.color, dash: t.dash });
                        }
                    }
                }
            }
            for k in &cells {
                let Some(tx) = k.n.child("txBody") else { continue };
                let pr = k.n.child("tcPr").unwrap_or(&empty);
                // The margins of a cell have different names.
                let m = |a: &str, d: u32| pr.attr(a).map_or(d.to_string(), |v| v.chars().filter(|c| c.is_ascii_digit() || *c == '-').collect());
                let body = format!(
                    "<bodyPr lIns='{}' rIns='{}' tIns='{}' bIns='{}' anchor='{}' vert='{}'/>",
                    m("marL", 91440), m("marR", 91440), m("marT", 45720), m("marB", 45720),
                    match pr.attr("anchor") { Some("ctr") => "ctr", Some("b") => "b", _ => "t" },
                    match pr.attr("vert") { Some("vert") => "vert", Some("vert270") => "vert270", _ => "horz" }
                );
                let Ok(body) = Node::read(body.as_bytes()) else { continue };
                let ps = parts(k.f, k.c);
                let st: Vec<&Node> = ps.iter().filter_map(|p| p.child("tcTxStyle")).collect();
                let color = st.iter().find_map(|s| self.theme.color_dml(s).or_else(|| self.theme.color_dml(s.child("fontRef")?)));
                let bold = st.iter().find_map(|s| s.attr("b")).map(|b| b == "on");
                let lists: Vec<&Node> = tx.child("lstStyle").into_iter().chain(&def).collect();
                let n = tx.child("lstStyle").is_some() as usize;
                let h = Inheritance { lists, bodies: vec![&body], color: color.map(|c| (n, c)), bold };
                let bbox = [xs[k.c], ys[k.f], xs[k.cf] - xs[k.c], ys[k.ff] - ys[k.f]];
                let before = std::mem::replace(&mut self.rels, rels.clone());
                let (h0, p0) = (o.checkpoints.len(), o.pars.len());
                let uses = self.text(tx, &h, bbox, o, paints);
                self.rels = before;
                if paints && self.m.edit {
                    let text = crate::TextView { body: tx.id, bbox, checkpoints: o.checkpoints.drain(h0..).collect(), paragraphs: o.pars.drain(p0..).collect(), ..Default::default() };
                    self.cells.push(crate::CellView { row: k.f, col: k.c, bbox, text });
                }
                if !paints {
                    let any: f32 = heights[k.f..k.ff].iter().sum();
                    heights[k.ff - 1] += (uses - any).max(0.);
                }
            }
        }
    }
}

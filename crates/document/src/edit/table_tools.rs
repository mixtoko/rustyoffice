//! Table properties (width, alignment, indent, header row, rows split between pages), built-in
//! table styles applied as direct formatting (AutoFormat), and splitting and joining tables.
use super::*;

pub(super) const TBLPR_ORDER: &[&str] = &[
    "tblStyle", "tblpPr", "tblOverlap", "bidiVisual", "tblStyleRowBandSize", "tblStyleColBandSize", "tblW", "jc", "tblCellSpacing", "tblInd", "tblBorders", "shd", "tblLayout",
    "tblCellMar", "tblLook", "tblCaption", "tblDescription",
];
const TRPR_ORDER: &[&str] = &["cnfStyle", "divId", "gridBefore", "gridAfter", "wBefore", "wAfter", "cantSplit", "trHeight", "tblHeader", "tblCellSpacing", "jc", "hidden"];
const TCPR_ORDER: &[&str] = &["cnfStyle", "tcW", "gridSpan", "hMerge", "vMerge", "tcBorders", "shd", "noWrap", "tcMar", "textDirection", "tcFitText", "vAlign", "hideMark"];

/// What the table properties dialog shows and changes.
#[derive(Clone, Debug, PartialEq)]
pub struct TableProps {
    /// Width in points; `None` fits the columns.
    pub width: Option<f32>,
    pub align: Align,
    /// From the left margin, in points.
    pub indent: f32,
    /// The first row repeats at the top of each page.
    pub header: bool,
    /// Rows may be split between pages.
    pub rows_split: bool,
}

/// A built-in look for a table: header and band colours, borders.
pub struct TableStyle {
    pub name: &'static str,
    pub header_fill: Option<u32>,
    pub header_text: Option<u32>,
    pub header_bold: bool,
    /// Fill of every other row of the body.
    pub band: Option<u32>,
    /// Lines between all cells, or only under the header and at the top and bottom.
    pub grid: bool,
    pub line: u32,
}
pub const TABLE_STYLES: [TableStyle; 6] = [
    TableStyle { name: "Cuadrícula", header_fill: None, header_text: None, header_bold: true, band: None, grid: true, line: 0x000000 },
    TableStyle { name: "Gris", header_fill: Some(0xD9D9D9), header_text: None, header_bold: true, band: Some(0xF2F2F2), grid: true, line: 0xA6A6A6 },
    TableStyle { name: "Azul", header_fill: Some(0x4472C4), header_text: Some(0xFFFFFF), header_bold: true, band: Some(0xD9E2F3), grid: true, line: 0x8EAADB },
    TableStyle { name: "Verde", header_fill: Some(0x70AD47), header_text: Some(0xFFFFFF), header_bold: true, band: Some(0xE2EFD9), grid: true, line: 0xA8D08D },
    TableStyle { name: "Naranja", header_fill: Some(0xED7D31), header_text: Some(0xFFFFFF), header_bold: true, band: Some(0xFBE4D5), grid: true, line: 0xF4B083 },
    TableStyle { name: "Sencilla", header_fill: None, header_text: None, header_bold: true, band: None, grid: false, line: 0x000000 },
];

fn twips(v: f32) -> String {
    ((v * 20.).round() as i64).to_string()
}
fn rows_of(t: &Elem) -> Vec<usize> {
    t.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(x) if x.is("tr"))).map(|(i, _)| i).collect()
}

impl Editor {
    /// The table that holds a paragraph: its parent, its place there and a copy.
    fn table_at(&self, p: u32) -> R<(u32, usize, Elem)> {
        let r = self.root(p);
        let c = r.path(p).ok_or("el cursor no está en el documento")?;
        let k = (1..c.len()).rev().find(|n| r.at_path(&c[..*n]).is_some_and(|x| x.is("tbl"))).ok_or("el cursor no está en una tabla")?;
        let parent = r.at_path(&c[..k - 1]).ok_or("tabla sin padre")?;
        Ok((parent.id, c[k - 1], r.at_path(&c[..k]).ok_or("tabla sin padre")?.clone()))
    }

    pub fn table_props(&self, p: u32) -> Option<TableProps> {
        let (_, _, t) = self.table_at(p).ok()?;
        let pr = t.child("tblPr");
        let attr = |n: &str, a: &str| pr.and_then(|x| x.child(n)).and_then(|x| x.attr(a));
        let width = match (attr("tblW", "type").as_deref(), attr("tblW", "w").and_then(|w| w.parse::<f32>().ok())) {
            (Some("dxa") | None, Some(w)) if w > 0. => Some(w / 20.),
            _ => None,
        };
        let align = match attr("jc", "val").as_deref() {
            Some("center") => Align::Center,
            Some("right" | "end") => Align::Right,
            _ => Align::Left,
        };
        let indent = attr("tblInd", "w").and_then(|w| w.parse::<f32>().ok()).map_or(0., |w| w / 20.);
        let rows: Vec<&Elem> = t.elems().filter(|x| x.is("tr")).collect();
        let header = rows.first().and_then(|f| f.child("trPr")).and_then(|p| p.child("tblHeader")).is_some_and(|h| h.attr("val").as_deref() != Some("0") && h.attr("val").as_deref() != Some("false"));
        let rows_split = !rows.iter().any(|f| f.child("trPr").and_then(|p| p.child("cantSplit")).is_some_and(|h| h.attr("val").as_deref() != Some("0") && h.attr("val").as_deref() != Some("false")));
        Some(TableProps { width, align, indent, header, rows_split })
    }

    fn trpr_mut<'a>(&mut self, f: &'a mut Elem) -> &'a mut Elem {
        if f.child("trPr").is_none() {
            let x = self.e("trPr", &[]);
            let j = f.children.iter().position(|h| matches!(h, Child::E(x) if x.is("tc"))).unwrap_or(f.children.len());
            f.children.insert(j, Child::E(x));
        }
        f.child_mut("trPr").expect("recién puesto")
    }
    fn put(&mut self, parent: &mut Elem, n: &str, attrs: &[(&str, &str)], order: &[&str]) {
        parent.remove(n);
        let x = self.e(n, attrs);
        insert(parent, x, order);
    }

    /// Width, alignment, indent, header row and split rows of the table at the cursor. A new
    /// width scales the columns.
    pub fn set_table_props(&mut self, sel: Selection, p: &TableProps) -> R<Selection> {
        let (parent, i, mut t) = self.table_at(sel.1.p)?;
        let grid: Vec<f32> = t.child("tblGrid").map(|g| g.elems().filter(|c| c.is("gridCol")).map(|c| c.attr("w").and_then(|w| w.parse::<f32>().ok()).unwrap_or(0.) / 20.).collect()).unwrap_or_default();
        let total: f32 = grid.iter().sum();
        let scale = match p.width {
            Some(w) if total > 0. && w > 0. => (w / total).clamp(0.05, 20.),
            _ => 1.,
        };
        let p = p.clone();
        self.step(sel, false, |e| {
            if t.child("tblPr").is_none() {
                let x = e.e("tblPr", &[]);
                t.children.insert(0, Child::E(x));
            }
            let pr = t.child_mut("tblPr").expect("recién puesto");
            match p.width {
                Some(w) => e.put(pr, "tblW", &[("w", &twips(w.clamp(10., 5000.))), ("type", "dxa")], TBLPR_ORDER),
                None => e.put(pr, "tblW", &[("w", "0"), ("type", "auto")], TBLPR_ORDER),
            }
            let jc = match p.align {
                Align::Center => "center",
                Align::Right => "right",
                _ => "left",
            };
            e.put(pr, "jc", &[("val", jc)], TBLPR_ORDER);
            if p.indent.abs() > 0.01 && p.align == Align::Left {
                e.put(pr, "tblInd", &[("w", &twips(p.indent.clamp(-1000., 1000.))), ("type", "dxa")], TBLPR_ORDER);
            } else {
                pr.remove("tblInd");
            }
            // The columns follow the new width.
            if scale != 1. {
                t.walk_mut(&mut |x| {
                    if x.is("gridCol") || x.is("tcW") && x.attr("type").as_deref().is_none_or(|k| k == "dxa") {
                        if let Some(w) = x.attr("w").and_then(|w| w.parse::<f32>().ok()) {
                            let k = format!("{}:w", x.prefix());
                            x.set_attr(&k, &((w * scale).round() as i64).to_string());
                        }
                    }
                });
            }
            for (n, k) in rows_of(&t).into_iter().enumerate() {
                let Child::E(f) = &mut t.children[k] else { continue };
                let tr = e.trpr_mut(f);
                if n == 0 && p.header {
                    e.put(tr, "tblHeader", &[], TRPR_ORDER);
                } else if n == 0 {
                    tr.remove("tblHeader");
                }
                if p.rows_split {
                    tr.remove("cantSplit");
                } else {
                    e.put(tr, "cantSplit", &[], TRPR_ORDER);
                }
            }
            e.subst(parent, i, 1, vec![Child::E(t)]);
            Ok(sel)
        })
    }

    /// Gives the table at the cursor one of the built-in looks: header and band fills, borders,
    /// header text. The first row is the header.
    pub fn autoformat_table(&mut self, sel: Selection, style: usize) -> R<Selection> {
        let st = TABLE_STYLES.get(style).ok_or("estilo de tabla desconocido")?;
        let (parent, i, mut t) = self.table_at(sel.1.p)?;
        self.step(sel, false, |e| {
            let rs = rows_of(&t);
            let n = rs.len();
            for (r, k) in rs.into_iter().enumerate() {
                let Child::E(f) = &mut t.children[k] else { continue };
                let header = r == 0;
                let fill = if header { st.header_fill } else if r % 2 == 0 { st.band } else { None };
                let cs: Vec<usize> = f.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(x) if x.is("tc"))).map(|x| x.0).collect();
                for h in cs {
                    let Child::E(c) = &mut f.children[h] else { continue };
                    if c.child("tcPr").is_none() {
                        let x = e.e("tcPr", &[]);
                        c.children.insert(0, Child::E(x));
                    }
                    let pr = c.child_mut("tcPr").expect("recién puesto");
                    match fill {
                        Some(color) => e.put(pr, "shd", &[("val", "clear"), ("color", "auto"), ("fill", &format!("{color:06X}"))], TCPR_ORDER),
                        None => {
                            pr.remove("shd");
                        }
                    }
                    pr.remove("tcBorders");
                    let mut b = e.e("tcBorders", &[]);
                    let color = format!("{:06X}", st.line);
                    for side in ["top", "left", "bottom", "right"] {
                        let on = st.grid || match side {
                            "top" => r <= 1,
                            "bottom" => header || r + 1 == n,
                            _ => false,
                        };
                        let l = if on { e.e(side, &[("val", "single"), ("sz", if header && side == "bottom" { "8" } else { "4" }), ("space", "0"), ("color", &color)]) } else { e.e(side, &[("val", "nil")]) };
                        b.children.push(Child::E(l));
                    }
                    insert(pr, b, TCPR_ORDER);
                }
            }
            // The header's text: bold and in its colour.
            let mut runs = vec![];
            if let Some(Child::E(f)) = rows_of(&t).first().and_then(|k| t.children.get(*k)) {
                f.walk(&mut |x| {
                    if x.is("r") {
                        runs.push(x.id);
                    }
                });
            }
            for id in runs {
                let mut adds = vec![];
                if st.header_bold {
                    adds.push(e.e("b", &[]));
                }
                if let Some(c) = st.header_text {
                    adds.push(e.e("color", &[("val", &format!("{c:06X}"))]));
                }
                let fresh = e.e("rPr", &[]);
                let Some(run) = t.find_mut(id) else { continue };
                if run.child("rPr").is_none() {
                    run.children.insert(0, Child::E(fresh));
                }
                let Some(rp) = run.child_mut("rPr") else { continue };
                rp.remove("b");
                rp.remove("color");
                for x in adds {
                    insert(rp, x, R_ORDER);
                }
            }
            e.subst(parent, i, 1, vec![Child::E(t)]);
            Ok(sel)
        })
    }

    /// Splits the table before the cursor's row, with an empty paragraph between the halves.
    pub fn split_table(&mut self, sel: Selection) -> R<Selection> {
        let (parent, i, t) = self.table_at(sel.1.p)?;
        let rs = rows_of(&t);
        let row_id = rs.iter().copied().find(|k| matches!(&t.children[*k], Child::E(f) if f.find(sel.1.p).is_some())).ok_or("el cursor no está en una fila")?;
        if row_id == rs[0] {
            return Err("el cursor está en la primera fila: no hay nada que dividir".into());
        }
        self.step(sel, false, |e| {
            let mut a = t.clone();
            let mut b = e.tree.copy(&t);
            // The first half keeps the rows before, the second the rest (and the table's properties).
            a.children.truncate(row_id);
            let cut = rs.iter().position(|k| *k == row_id).unwrap_or(0);
            let b_rows: Vec<usize> = rows_of(&b);
            for k in b_rows[..cut].iter().rev() {
                b.children.remove(*k);
            }
            let p = e.e("p", &[]);
            let new = p.id;
            e.subst(parent, i, 1, vec![Child::E(a), Child::E(p), Child::E(b)]);
            let s = TextPos { p: new, i: 0 };
            Ok((s, s))
        })
    }

    /// Joins the table at the cursor with the next one, when only empty paragraphs are between.
    pub fn join_tables(&mut self, sel: Selection) -> R<Selection> {
        let (parent, i, t) = self.table_at(sel.1.p)?;
        let r = self.root(sel.1.p);
        let holder = r.find(parent).ok_or("tabla sin padre")?;
        let mut j = i + 1;
        while let Some(Child::E(x)) = holder.children.get(j) {
            let empty = x.is("p") && x.child("pPr").is_none_or(|p| p.child("sectPr").is_none()) && x.elems().all(|y| y.is("pPr") || y.is("bookmarkStart") || y.is("bookmarkEnd") || y.is("proofErr"));
            if !empty {
                break;
            }
            j += 1;
        }
        let next = match holder.children.get(j) {
            Some(Child::E(x)) if x.is("tbl") => x.clone(),
            _ => return Err("no hay otra tabla justo después".into()),
        };
        self.step(sel, false, |e| {
            let mut a = t;
            let rows: Vec<Child> = next.children.iter().filter(|h| matches!(h, Child::E(x) if x.is("tr"))).cloned().collect();
            a.children.extend(rows);
            e.subst(parent, i, j + 1 - i, vec![Child::E(a)]);
            Ok(sel)
        })
    }
}

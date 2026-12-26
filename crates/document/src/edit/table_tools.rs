//! Table properties (width, alignment, indent, header rows, how it is split between pages), and
//! splitting and joining tables.
use super::*;

pub(super) const TBLPR_ORDER: &[&str] = &[
    "tblStyle", "tblpPr", "tblOverlap", "bidiVisual", "tblStyleRowBandSize", "tblStyleColBandSize", "tblW", "jc", "tblCellSpacing", "tblInd", "tblBorders", "shd", "tblLayout",
    "tblCellMar", "tblLook", "tblCaption", "tblDescription",
];
const TRPR_ORDER: &[&str] = &["cnfStyle", "divId", "gridBefore", "gridAfter", "wBefore", "wAfter", "cantSplit", "trHeight", "tblHeader", "tblCellSpacing", "jc", "hidden"];

/// What the table properties dialog shows and changes.
#[derive(Clone, Debug, PartialEq)]
pub struct TableProps {
    /// Width in points; `None` fits the columns.
    pub width: Option<f32>,
    /// The width as a share of the text, from 0 to 1, if it is said that way.
    pub share: Option<f32>,
    pub align: Align,
    /// From the left margin, in points.
    pub indent: f32,
    /// The first rows that repeat at the top of each page.
    pub header: u32,
    /// Rows may be split between pages.
    pub rows_split: bool,
    /// All of it on one page, if it fits.
    pub whole: bool,
    /// On the page of the paragraph after it.
    pub with_next: bool,
    /// Where it goes, if the text goes round it.
    pub float: Option<crate::typography::TableFloat>,
}

/// The columns and the cells wider or narrower; not what a tracked change says that they were.
fn scale_widths(x: &mut Elem, scale: f32) {
    if x.is("gridCol") || x.is("tcW") && x.attr("type").as_deref().is_none_or(|k| k == "dxa") {
        if let Some(w) = x.attr("w").and_then(|w| w.parse::<f32>().ok()) {
            let k = format!("{}:w", x.prefix());
            x.set_attr(&k, &((w * scale).round() as i64).to_string());
        }
    }
    x.elems_mut().filter(|x| !x.local().ends_with("Change")).for_each(|x| scale_widths(x, scale));
}
fn twips(v: f32) -> String {
    ((v * 20.).round() as i64).to_string()
}
pub(super) fn is_on(f: &Elem, n: &str) -> bool {
    f.child(n).is_some_and(|h| !matches!(h.attr("val").as_deref(), Some("0" | "false" | "off")))
}
/// Whether a row stays with the next one: the first paragraph of all its cells does.
fn stays(f: &Elem) -> bool {
    let first = |c: &Elem| c.elems().find(|x| !x.is("tcPr")).is_some_and(|p| p.is("p") && p.child("pPr").is_some_and(|q| is_on(q, "keepNext")));
    f.elems().any(|c| c.is("tc")) && f.elems().filter(|c| c.is("tc")).all(first)
}
/// A share of the text as Word writes it: in fiftieths of a percent, or with its sign.
fn share_of(w: &str) -> Option<f32> {
    let v = match w.strip_suffix('%') {
        Some(p) => p.parse::<f32>().ok()? / 100.,
        None => w.parse::<f32>().ok()? / 5000.,
    };
    (v > 0. && v <= 3.).then_some(v)
}
fn rows_of(t: &Elem) -> Vec<usize> {
    t.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(x) if x.is("tr"))).map(|(i, _)| i).collect()
}

impl Editor {
    /// The table that holds a paragraph: its parent, its place there and a copy.
    pub(super) fn table_at(&self, p: u32) -> R<(u32, usize, Elem)> {
        self.table_ref(p).map(|(parent, i, t)| (parent, i, t.clone()))
    }
    /// The same without copying it, to look only.
    pub(super) fn table_ref(&self, p: u32) -> R<(u32, usize, &Elem)> {
        let r = self.root(p);
        let c = r.path(p).ok_or("el cursor no está en el documento")?;
        let k = (1..c.len()).rev().find(|n| r.at_path(&c[..*n]).is_some_and(|x| x.is("tbl"))).ok_or("el cursor no está en una tabla")?;
        let parent = r.at_path(&c[..k - 1]).ok_or("tabla sin padre")?;
        Ok((parent.id, c[k - 1], r.at_path(&c[..k]).ok_or("tabla sin padre")?))
    }

    pub fn table_props(&self, p: u32) -> Option<TableProps> {
        let (_, _, t) = self.table_at(p).ok()?;
        let pr = t.child("tblPr");
        let attr = |n: &str, a: &str| pr.and_then(|x| x.child(n)).and_then(|x| x.attr(a));
        let width = match (attr("tblW", "type").as_deref(), attr("tblW", "w").and_then(|w| w.parse::<f32>().ok())) {
            (Some("dxa") | None, Some(w)) if w > 0. => Some(w / 20.),
            _ => None,
        };
        let share = attr("tblW", "w").filter(|_| attr("tblW", "type").as_deref() == Some("pct")).and_then(|w| share_of(&w));
        let align = match attr("jc", "val").as_deref() {
            Some("center") => Align::Center,
            Some("right" | "end") => Align::Right,
            _ => Align::Left,
        };
        let indent = attr("tblInd", "w").and_then(|w| w.parse::<f32>().ok()).map_or(0., |w| w / 20.);
        let rows: Vec<&Elem> = t.elems().filter(|x| x.is("tr")).collect();
        let on = |f: &&Elem, n: &str| f.child("trPr").is_some_and(|p| is_on(p, n));
        let header = rows.iter().take_while(|f| on(f, "tblHeader")).count() as u32;
        let rows_split = !rows.iter().any(|f| on(f, "cantSplit"));
        let (last, others) = rows.split_last()?;
        let whole = !others.is_empty() && others.iter().all(|f| stays(f));
        Some(TableProps { width, share, align, indent, header, rows_split, whole, with_next: stays(last), float: self.table_float(p) })
    }

    fn trpr_mut<'a>(&mut self, f: &'a mut Elem) -> &'a mut Elem {
        if f.child("trPr").is_none() {
            let x = self.e("trPr", &[]);
            let j = f.children.iter().position(|h| matches!(h, Child::E(x) if x.is("tc"))).unwrap_or(f.children.len());
            f.children.insert(j, Child::E(x));
        }
        f.child_mut("trPr").expect("recién puesto")
    }
    /// The paragraphs of a row stay with the next one, or no longer do.
    fn stay(&mut self, f: &mut Elem, on: bool) {
        for p in f.elems_mut().filter(|c| c.is("tc")).flat_map(|c| c.elems_mut()).filter(|p| p.is("p")) {
            if p.child("pPr").is_none() {
                if !on {
                    continue;
                }
                let x = self.e("pPr", &[]);
                p.children.insert(0, Child::E(x));
            }
            let q = p.child_mut("pPr").expect("recién puesto");
            q.remove("keepNext");
            if on {
                self.put(q, "keepNext", &[], PPR_ORDER);
            }
        }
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
        let was = self.table_props(sel.1.p).ok_or("el cursor no está en una tabla")?;
        let scale = match p.width {
            Some(w) if total > 0. && w > 0. && p.width != was.width => (w / total).clamp(0.05, 20.),
            _ => 1.,
        };
        let p = p.clone();
        self.step(sel, false, |e| {
            let before = t.clone();
            if t.child("tblPr").is_none() {
                let x = e.e("tblPr", &[]);
                t.children.insert(0, Child::E(x));
            }
            let pr = t.child_mut("tblPr").expect("recién puesto");
            // What is as it was keeps what the file says, to the last digit.
            match p.width.filter(|_| p.share.is_none()) {
                _ if (p.width, p.share) == (was.width, was.share) => {}
                None if p.share.is_some() => {
                    let k = (p.share.unwrap_or(1.).clamp(0.01, 3.) * 5000.).round() as i64;
                    e.put(pr, "tblW", &[("w", &k.to_string()), ("type", "pct")], TBLPR_ORDER)
                }
                Some(w) => e.put(pr, "tblW", &[("w", &twips(w.clamp(10., 5000.))), ("type", "dxa")], TBLPR_ORDER),
                None => e.put(pr, "tblW", &[("w", "0"), ("type", "auto")], TBLPR_ORDER),
            }
            let jc = match p.align {
                Align::Center => "center",
                Align::Right => "right",
                _ => "left",
            };
            if p.align != was.align {
                e.put(pr, "jc", &[("val", jc)], TBLPR_ORDER);
            }
            if p.align == was.align && p.indent == was.indent {
            } else if p.indent.abs() > 0.01 && p.align == Align::Left {
                e.put(pr, "tblInd", &[("w", &twips(p.indent.clamp(-1000., 1000.))), ("type", "dxa")], TBLPR_ORDER);
            } else {
                pr.remove("tblInd");
            }
            e.write_float(pr, was.float.as_ref(), p.float.as_ref());
            // The columns follow the new width.
            if scale != 1. {
                scale_widths(&mut t, scale);
            }
            let rs = rows_of(&t);
            for (n, k) in rs.iter().enumerate() {
                let Child::E(f) = &mut t.children[*k] else { continue };
                // Only what changes: a row may stay with the next one on its own.
                let last = n + 1 == rs.len();
                if last && p.with_next != was.with_next || !last && p.whole != was.whole {
                    e.stay(f, if last { p.with_next } else { p.whole });
                }
                if (p.header, p.rows_split) == (was.header, was.rows_split) {
                    continue;
                }
                let tr = e.trpr_mut(f);
                if p.header != was.header {
                    if n < p.header as usize {
                        e.put(tr, "tblHeader", &[], TRPR_ORDER);
                    } else {
                        tr.remove("tblHeader");
                    }
                }
                if p.rows_split != was.rows_split {
                    if p.rows_split {
                        tr.remove("cantSplit");
                    } else {
                        e.put(tr, "cantSplit", &[], TRPR_ORDER);
                    }
                }
            }
            e.note_table(&before, &mut t);
            e.subst(parent, i, 1, vec![Child::E(t)]);
            match &p.float {
                Some(f) if was.float.is_none_or(|w| w.h != f.h) => e.settle_float(sel.1.p, f)?,
                None if was.float.is_some() => {
                    e.keep_apart(parent, i + 1);
                    e.keep_apart(parent, i);
                }
                _ => {}
            }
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
            if e.doc.track_changes {
                return e.split_tracked((parent, i), t, &rs, row_id, sel);
            }
            let mut a = t.clone();
            let mut b = e.tree.copy(&t);
            // The first half keeps the rows before, the second the rest (and the table's properties).
            a.children.truncate(row_id);
            let cut = rs.iter().position(|k| *k == row_id).unwrap_or(0);
            let b_rows: Vec<usize> = rows_of(&b);
            for k in b_rows[..cut].iter().rev() {
                b.children.remove(*k);
            }
            table_styles::forget_places(&mut a);
            table_styles::forget_places(&mut b);
            e.not_over_others(&mut b);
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
            if e.doc.track_changes {
                return e.join_tracked((parent, i, j), t, &next, sel);
            }
            let mut a = t;
            let rows: Vec<Child> = next.children.iter().filter(|h| matches!(h, Child::E(x) if x.is("tr"))).cloned().collect();
            a.children.extend(rows);
            table_styles::forget_places(&mut a);
            e.subst(parent, i, j + 1 - i, vec![Child::E(a)]);
            Ok(sel)
        })
    }
}

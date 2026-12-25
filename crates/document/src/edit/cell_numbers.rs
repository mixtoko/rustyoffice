//! Numbers typed in the cells of a table that recognizes them (Table > Recognize Numbers, off
//! unless asked for): on leaving the cell the number goes to the right and is kept beside its text,
//! with its format, that the next one typed there takes.
use super::*;
use crate::table_formula::{format_number, parse_number_in};

/// The attribute of the table, and that of the cell: as the converter to ODT keeps it.
const TABLE: &str = "ro:numbers";
const VALUE: &str = "ro:value";

fn escaped(s: &str) -> String {
    s.replace('%', "%25").replace(';', "%3B").replace('|', "%7C").replace('&', "%26")
}
/// The format in what a cell keeps.
fn format_in(kept: &str) -> Option<String> {
    let f = kept.split(['|', '&']).next()?.split(';').find_map(|x| x.strip_prefix("ro:format="))?;
    Some(f.replace("%26", "&").replace("%7C", "|").replace("%3B", ";").replace("%25", "%")).filter(|f| f.contains(['0', '#']) && f.len() <= 60)
}
/// The format that a number is typed with, with the dot for decimals: nothing if it says nothing.
fn format_typed(t: &str, decimal: char) -> Option<String> {
    let t = t.trim().trim_start_matches(['-', '−', '+', '(']).trim_end_matches(')').trim();
    let (first, last) = (t.find(|c: char| c.is_ascii_digit())?, t.rfind(|c: char| c.is_ascii_digit())?);
    let (body, group) = (&t[first..=last], if decimal == ',' { '.' } else { ',' });
    let (whole, decimals) = body.split_once(decimal).map_or((body, 0), |(a, b)| (a, b.len()));
    let mut f = t[..first].trim_start_matches(['-', '−']).to_string();
    f += if whole.contains(group) { "#,##0" } else { "0" };
    if decimals > 0 {
        f += ".";
        f += &"0".repeat(decimals.min(10));
    }
    f += &t[last + 1..];
    (f != "0").then_some(f)
}
/// Whether a format has more than digits: a currency, a percent.
fn says_unit(f: &str) -> bool {
    f.contains(|c: char| !matches!(c, '0' | '#' | ',' | '.'))
}

impl Editor {
    /// Whether the table of a paragraph recognizes numbers, if it is in one.
    pub fn recognizes_numbers(&self, p: u32) -> Option<bool> {
        let (tbl, ..) = self.around(p)?;
        Some(tbl.child("tblPr").and_then(|x| x.attr("numbers")).as_deref() == Some("1"))
    }
    pub fn recognize_numbers(&mut self, sel: Selection, on: bool) -> R<Selection> {
        let (parent, i, mut t) = self.table_at(sel.1.p)?;
        self.step(sel, false, |e| {
            if t.child("tblPr").is_none() {
                let x = e.e("tblPr", &[]);
                t.children.insert(0, Child::E(x));
            }
            if let Some(pr) = t.child_mut("tblPr") {
                if on {
                    pr.set_attr("xmlns:ro", ooxml::chart::ODF_URI);
                    pr.set_attr(TABLE, "1");
                } else {
                    pr.remove_attr("numbers");
                }
            }
            e.subst(parent, i, 1, vec![Child::E(t)]);
            Ok(sel)
        })
    }
    /// The paragraph written in since it was last asked for, once the cursor is in another cell.
    pub fn left_after_typing(&mut self, now: u32) -> Option<u32> {
        let p = self.typed_in?;
        if p == now {
            return None;
        }
        let cell = |p| self.around(p).map(|x| x.2.id);
        let was = cell(p);
        if was.is_some() && was == cell(now) {
            return None;
        }
        self.typed_in = None;
        (was.is_some() && self.recognizes_numbers(p) == Some(true)).then_some(p)
    }
    /// Takes the text of the cell of `p` for a number, if it is one.
    pub fn recognize_number(&mut self, sel: Selection, p: u32) -> R<Selection> {
        let Some((_, _, tc)) = self.around(p) else { return Ok(sel) };
        let (parent, at, mut tc) = {
            let id = tc.id;
            let path = self.root(p).path(id).ok_or("no se encuentra la celda")?;
            let up = self.root(p).at_path(&path[..path.len() - 1]).ok_or("no se encuentra la celda")?;
            (up.id, path[path.len() - 1], tc.clone())
        };
        // Only a line of text, and nothing else, may be a number.
        let plain = {
            let mut inside = tc.elems().filter(|x| !x.is("tcPr"));
            let (Some(x), None) = (inside.next(), inside.next()) else { return Ok(sel) };
            x.is("p") && x.elems().all(|r| r.is("pPr") || r.is("r") && r.elems().all(|t| t.is("rPr") || t.is("t")) || matches!(r.local(), "bookmarkStart" | "bookmarkEnd" | "proofErr"))
        };
        let text = self.paragraph(p).map(|x| x.logical()).unwrap_or_default();
        let old = tc.child("tcPr").and_then(|x| x.attr("value"));
        let decimal = self.decimal_at(p);
        let value = parse_number_in(&text, decimal).filter(|_| plain);
        let right = self.paragraph(p).map(|x| x.prop.align) == Some(Align::Right);
        let Some(v) = value else {
            if old.is_none() {
                return Ok(sel);
            }
            // It is no longer one: nothing is left of the number.
            return self.step(sel, false, |e| {
                if let Some(pr) = tc.child_mut("tcPr") {
                    pr.remove_attr("value");
                }
                if let Some(pr) = tc.child_mut("p").and_then(|x| x.child_mut("pPr")) {
                    if pr.child("jc").and_then(|j| j.attr("val")).as_deref() == Some("right") {
                        pr.remove("jc");
                    }
                }
                e.subst(parent, at, 1, vec![Child::E(tc)]);
                Ok(sel)
            });
        };
        let typed = format_typed(&text, decimal);
        let kept = old.as_deref().and_then(format_in);
        let (format, shown) = match kept {
            Some(k) if !typed.as_deref().is_some_and(says_unit) => {
                // «7» in a cell of percents is 7 %.
                let shown = format_number(v, Some(&k), decimal == ',');
                (Some(k), shown)
            }
            _ => (typed, text.to_string()),
        };
        let v = if format.as_deref().is_some_and(|f| f.ends_with('%')) && !text.contains('%') { v / 100. } else { v };
        let kind = if format.as_deref().is_some_and(|f| f.ends_with('%')) { "percentage" } else { "float" };
        let mut said = format!("office:value-type={kind};office:value={v}");
        if let Some(f) = &format {
            said += &format!(";ro:format={}", escaped(f));
        }
        said += &format!("|ro:text={}&", escaped(&shown));
        if old.as_deref() == Some(&said) && shown == text {
            return Ok(sel);
        }
        self.step(sel, false, |e| {
            if tc.child("tcPr").is_none() {
                let x = e.e("tcPr", &[]);
                tc.children.insert(0, Child::E(x));
            }
            if let Some(pr) = tc.child_mut("tcPr") {
                pr.set_attr("xmlns:ro", ooxml::chart::ODF_URI);
                pr.set_attr(VALUE, &said);
            }
            if let Some(x) = tc.child_mut("p") {
                if shown != text {
                    let rpr = x.elems().find(|r| r.is("r")).and_then(|r| r.child("rPr")).map(|r| e.tree.copy(r));
                    let run = e.run(&shown, rpr.as_ref());
                    x.children.retain(|c| !matches!(c, Child::E(r) if r.is("r")));
                    x.children.push(Child::E(run));
                }
                if !right {
                    if x.child("pPr").is_none() {
                        let q = e.e("pPr", &[]);
                        x.children.insert(0, Child::E(q));
                    }
                    let jc = e.aligned(Align::Right);
                    if let Some(q) = x.child_mut("pPr") {
                        q.remove("jc");
                        insert(q, jc, PPR_ORDER);
                    }
                }
            }
            e.subst(parent, at, 1, vec![Child::E(tc)]);
            Ok(sel)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(e: &Editor) -> Vec<(String, Align)> {
        let mut v = vec![];
        crate::all_paragraphs(&e.doc, &mut |p| v.push((p.logical().to_string(), p.prop.align)));
        v
    }

    #[test]
    fn typed_formats() {
        for (t, d, want) in [("1.234,50 €", ',', Some("#,##0.00 €")), ("7", ',', None), ("-7,5", ',', Some("0.0")), ("12 %", ',', Some("0 %")), ("$1,200", '.', Some("$#,##0")), ("(30)", '.', None)] {
            assert_eq!(format_typed(t, d).as_deref(), want, "{t}");
        }
        assert_eq!(format_in("office:value-type=float;office:value=3;ro:format=0%3B0|ro:text=3&").as_deref(), Some("0;0"));
        assert_eq!(format_in("ro:format=x|"), None);
    }

    /// Off, nothing happens. On, the number goes to the right with its value, the next one takes
    /// its format, and what is not a number leaves the cell as any other.
    #[test]
    fn a_number_is_recognized_on_leaving_its_cell() {
        let mut e = Editor::blank();
        let s = e.insert_table((e.start(), e.start()), 2, 2).unwrap();
        let ids: Vec<u32> = {
            let mut v = vec![];
            crate::all_paragraphs(&e.doc, &mut |p| if e.in_cell(p.id) { v.push(p.id) });
            v
        };
        let put = |e: &mut Editor, k: usize, t: &str| {
            let (p, next) = (ids[k], ids[(k + 1) % 4]);
            let all = (TextPos { p, i: 0 }, TextPos { p, i: e.len(p) });
            e.write(all, t, &[CharFormat::Language("es-ES".into())]).unwrap();
            assert_eq!(e.left_after_typing(p), None);
            let to = (TextPos { p: next, i: 0 }, TextPos { p: next, i: 0 });
            let left = e.left_after_typing(next);
            if let Some(q) = left {
                e.recognize_number(to, q).unwrap();
            }
            left.is_some()
        };
        assert!(!put(&mut e, 0, "5"));
        assert_eq!(cells(&e)[0], ("5".into(), Align::Left));
        e.recognize_numbers(s, true).unwrap();
        assert_eq!(e.recognizes_numbers(ids[3]), Some(true));
        assert!(put(&mut e, 0, "1.234,50 €"));
        assert_eq!(cells(&e)[0], ("1.234,50 €".into(), Align::Right));
        assert!(put(&mut e, 0, "3"));
        assert_eq!(cells(&e)[0], ("3,00 €".into(), Align::Right));
        e.undo(false);
        assert_eq!(cells(&e)[0].0, "3");
        put(&mut e, 0, "3");
        put(&mut e, 1, "12 %");
        put(&mut e, 1, "7");
        assert_eq!(cells(&e)[1], ("7 %".into(), Align::Right));
        put(&mut e, 2, "Total");
        assert_eq!(cells(&e)[2], ("Total".into(), Align::Left));
        put(&mut e, 0, "nada");
        assert_eq!(cells(&e)[0], ("nada".into(), Align::Left));
        let d = Editor::from_package(ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap()).unwrap();
        assert_eq!(cells(&d), cells(&e));
        e.recognize_numbers(s, false).unwrap();
        assert_eq!(e.recognizes_numbers(ids[0]), Some(false));
    }
}
